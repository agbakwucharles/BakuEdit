//! Everything the interface can ask for, as one typed message. The desktop app and the test bridge pass messages on
//! unchanged, so both behave the same.

use crate::{
    ai::{self, segment, track, transcribe},
    audio::{RATE, analyze, output, store::Store},
    captions::{self, Cue},
    db::{Db, now},
    error::{Error, Result, invalid},
    export, ffmpeg,
    gpu::Gpu,
    jobs::{Cancel, Handle, Jobs},
    library::{self, Library, Pack},
    media::{derived, probe},
    model::{Media, Project},
    player::{self, Player},
    project::{self, Files},
    record::Recording,
    scene::{Options, Renderer},
    template::{self, Template},
    text,
    time::{Ticks, from_samples, seconds, to_samples},
};
use parking_lot::Mutex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    time::Duration,
};

pub enum Reply {
    Json(Value),
    Bytes(Vec<u8>),
}
impl From<Value> for Reply {
    fn from(v: Value) -> Self {
        Reply::Json(v)
    }
}
fn ok() -> Result<Reply> {
    Ok(Value::Null.into())
}
fn to(v: impl Serialize) -> Result<Reply> {
    Ok(serde_json::to_value(v)?.into())
}

/// The part of the settings that the engine needs. The interface keeps its own values in the same record.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EngineSettings {
    pub ffmpeg_dir: String,
    pub whisper_path: String,
    pub library_dir: String,
    pub models_dir: String,
    pub cache_dir: String,
    /// GB, 0 for the default
    pub cache_limit: f64,
    /// 0 for automatic
    pub workers: usize,
    pub memory_mb: usize,
    /// See `gpu::prefer`. Counts from the next start.
    pub gpu: String,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Request {
    Info,
    Capabilities,
    Devices,
    SettingsGet,
    SettingsSet {
        value: Value,
    },
    StateGet {
        key: String,
    },
    StateSet {
        key: String,
        value: Value,
    },
    Fonts,
    FontAdd {
        path: String,
    },

    Import {
        paths: Vec<String>,
    },
    Thumb {
        media: Media,
    },
    Strip {
        media: Media,
    },
    StripPlan {
        media: Media,
    },
    Wave {
        media: Media,
    },

    Load {
        project: Project,
        sequence: String,
    },
    Configure {
        config: player::Config,
    },
    Play {
        from: Ticks,
        rate: f64,
        looped: bool,
        range: Option<(Ticks, Ticks)>,
    },
    Pause,
    Seek {
        time: Ticks,
    },
    Status,
    Picture {
        after: u64,
    },
    Boxes {
        time: Ticks,
    },
    Sheet {
        project: Project,
        sequence: String,
        times: Vec<Ticks>,
        width: u32,
        height: u32,
    },
    Still {
        project: Project,
        sequence: String,
        time: Ticks,
        path: String,
    },

    Jobs,
    JobCancel {
        id: u64,
    },
    JobClear {
        id: Option<u64>,
    },

    Export {
        project: Project,
        sequence: String,
        settings: export::Settings,
    },
    Exports,
    Proxy {
        media: Media,
        height: u32,
    },
    Beats {
        media: Media,
    },
    Silence {
        media: Media,
        threshold: f64,
        min: f64,
    },
    Scenes {
        media: Media,
        threshold: f64,
    },
    Loudness {
        media: Media,
        from: Ticks,
        to: Ticks,
    },
    Transcribe {
        media: Media,
        from: Ticks,
        to: Ticks,
        options: transcribe::Request,
    },
    Cutout {
        media: Media,
        from: Ticks,
        to: Ticks,
    },
    Track {
        media: Media,
        region: track::Region,
        from: Ticks,
        to: Ticks,
    },
    Reframe {
        media: Media,
        from: Ticks,
        to: Ticks,
    },
    Stabilize {
        media: Media,
        strength: f64,
    },
    Models,
    ModelInstall {
        id: String,
    },
    ModelImport {
        id: String,
        path: String,
    },
    ModelRemove {
        id: String,
    },

    CaptionsRead {
        path: String,
    },
    CaptionsWrite {
        path: String,
        cues: Vec<Cue>,
    },

    ProjectSave {
        project: Project,
        path: String,
    },
    ProjectOpen {
        path: String,
    },
    ProjectAutosave {
        project: Project,
        path: Option<String>,
    },
    ProjectDiscard {
        id: String,
    },
    ProjectRecoverable,
    ProjectRecover {
        id: String,
    },
    ProjectRecent,
    ProjectForget {
        path: String,
    },
    ProjectBackups {
        id: String,
    },
    ProjectRelink {
        media: Vec<Media>,
        folder: String,
    },
    ProjectArchive {
        project: Project,
        path: String,
    },
    ProjectUnarchive {
        path: String,
        folder: String,
    },
    ProjectCredits {
        project: Project,
    },
    /// Writes the credits into a text file
    ProjectCreditsSave {
        project: Project,
        path: String,
    },
    ProjectCover {
        path: String,
    },

    LibraryList,
    LibraryFetch {
        url: String,
    },
    LibraryPreview {
        id: String,
    },
    LibraryDownload {
        id: String,
    },
    PackDownload {
        id: String,
    },
    PackInspect {
        path: String,
    },
    PackInstall {
        path: String,
    },
    PackBuild {
        pack: Pack,
        files: Vec<String>,
        path: String,
    },
    LibraryRemove {
        pack: Option<String>,
        asset: Option<String>,
        force: bool,
    },
    LibraryMedia {
        id: String,
    },
    Sticker {
        id: String,
    },
    Favorites,
    Favorite {
        kind: String,
        id: String,
        on: bool,
    },
    Used {
        kind: String,
    },
    Audition {
        path: String,
        from: f64,
    },
    AuditionStop,
    AuditionStatus,

    Templates,
    TemplateGet {
        id: String,
    },
    TemplateInstall {
        path: String,
    },
    TemplateRemove {
        id: String,
    },
    TemplateExport {
        template: Box<Template>,
        path: String,
    },
    TemplateSave {
        template: Box<Template>,
    },
    TemplateCover {
        id: String,
    },

    Presets,
    PresetSave {
        id: String,
        kind: String,
        name: String,
        body: Value,
    },
    PresetRemove {
        id: String,
    },

    RecordSources,
    RecordStart {
        kind: String,
        source: String,
        fps: u32,
        microphone: Option<String>,
    },
    RecordState,
    RecordStop,

    Storage,
    StorageClear {
        what: String,
    },
}

struct Audition {
    path: String,
    length: i64,
    start: i64,
    out: output::Output,
    stop: Arc<AtomicBool>,
    fed: Arc<AtomicI64>,
}
// The stream is only created and dropped behind a mutex.
struct Hold<T>(T);
#[allow(unsafe_code)]
// SAFETY: cpal asserts at compile time that its streams are Send on every platform BakuEdit supports.
unsafe impl<T> Send for Hold<T> {}

pub struct Engine {
    data: PathBuf,
    settings: Mutex<EngineSettings>,
    pub db: Db,
    pub jobs: Arc<Jobs>,
    pub player: Arc<Player>,
    store: Arc<Store>,
    still: Mutex<Option<Renderer>>,
    audition: Mutex<Option<Hold<Audition>>>,
    recording: Recording,
    /// Packs that come with the app
    bundled: Vec<PathBuf>,
    default_cache: PathBuf,
}

impl Engine {
    pub fn new(data: &Path, cache: &Path, bundled: Vec<PathBuf>) -> Result<Arc<Engine>> {
        std::fs::create_dir_all(data)?;
        let db = Db::open(&data.join("bakuedit.db"))?;
        let s: EngineSettings = db.get("settings")?.unwrap_or_default();
        ffmpeg::set_tools(Some(Path::new(&s.ffmpeg_dir)));
        crate::gpu::prefer(&s.gpu);
        let cache_dir = if s.cache_dir.is_empty() { cache.to_path_buf() } else { PathBuf::from(&s.cache_dir) };
        std::fs::create_dir_all(&cache_dir)?;
        crate::media::hdr::keep_in(&cache_dir);
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let jobs = Jobs::new(if s.workers > 0 { s.workers } else { (cores / 2).clamp(2, 6) });
        let store = Arc::new(Store::new(cache_dir.join("sound")));
        let e = Arc::new(Engine {
            data: data.into(),
            settings: Mutex::new(s),
            db,
            player: Player::new(store.clone(), jobs.clone()),
            jobs,
            store,
            still: Mutex::default(),
            audition: Mutex::default(),
            recording: Recording::default(),
            bundled,
            default_cache: cache.into(),
        });
        e.first_run();
        let me = e.clone();
        std::thread::spawn(move || {
            if let Err(x) = me.prune() {
                log::warn!("cleaning the cache: {x}");
            }
            // Fonts that the user added earlier
            for f in std::fs::read_dir(me.data.join("fonts")).into_iter().flatten().flatten() {
                drop(text::load_font(&f.path()));
            }
        });
        Ok(e)
    }

    fn first_run(self: &Arc<Self>) {
        for p in &self.bundled {
            let Ok(pack) = Library::inspect(p) else { continue };
            let have = self.db.rows("SELECT version FROM packs WHERE id = ?1", [&pack.id], |r| r.get::<_, String>(0)).unwrap_or_default();
            // A pack that the user deleted stays deleted.
            let key = format!("bundled:{}", pack.id);
            let seen: Option<String> = self.db.get(&key).ok().flatten();
            if have.first().is_none_or(|v| library::newer(&pack.version, v)) && seen.as_deref() != Some(&pack.version) {
                let (me, p) = (self.clone(), p.clone());
                self.jobs.start("pack", format!("Setting up {}", pack.name), move |h| {
                    me.library().install(&p, &h.cancel, &mut |x| h.progress(x, ""))?;
                    me.db.set(&key, &pack.version)?;
                    Ok(json!({ "id": pack.id }))
                });
            }
        }
    }

    fn cache(&self) -> PathBuf {
        let c = self.settings.lock().cache_dir.clone();
        if c.is_empty() { self.default_cache.clone() } else { c.into() }
    }
    fn models(&self) -> PathBuf {
        let c = self.settings.lock().models_dir.clone();
        if c.is_empty() { self.data.join("models") } else { c.into() }
    }
    fn library(&self) -> Library<'_> {
        let c = self.settings.lock().library_dir.clone();
        Library { db: &self.db, dir: if c.is_empty() { self.data.join("library") } else { c.into() } }
    }
    fn files(&self) -> Files<'_> {
        Files { db: &self.db, data: self.data.clone() }
    }
    fn memory(&self) -> usize {
        match self.settings.lock().memory_mb {
            0 => 512,
            n => n.clamp(128, 16_384),
        }
    }

    fn job(
        self: &Arc<Self>,
        kind: &str,
        title: String,
        f: impl FnOnce(&Arc<Engine>, &Handle) -> Result<Value> + Send + 'static,
    ) -> Result<Reply> {
        let me = self.clone();
        to(self.jobs.start(kind, title, move |h| f(&me, h)))
    }

    /// Draws small pictures of a project side by side.
    pub fn sheet(&self, p: &Project, sequence: &str, times: &[Ticks], w: u32, h: u32, o: &Options) -> Result<Vec<u8>> {
        if times.is_empty() || times.len() > 64 || w == 0 || h == 0 || w > 4096 || h > 4096 {
            return invalid("The preview has an impossible size.");
        }
        p.validate()?;
        let n = times.len();
        let mut out = vec![0u8; w as usize * h as usize * 4 * n];
        {
            let mut g = self.still.lock();
            if g.is_none() {
                *g = Some(Renderer::new(96 << 20, false)?);
            }
            let r = g.as_mut().expect("created");
            for (i, t) in times.iter().enumerate() {
                let px = r.pixels(p, sequence, *t, w, h, o)?;
                let row = w as usize * 4;
                for y in 0..h as usize {
                    let to = (y * n + i) * row;
                    out[to..to + row].copy_from_slice(&px[y * row..(y + 1) * row]);
                }
            }
            r.sources.retain(|_| false);
        }
        let f = tempfile::NamedTempFile::new()?;
        derived::save_png(f.path(), w * n as u32, h, &out)?;
        Ok(std::fs::read(f.path())?)
    }

    pub fn handle(self: &Arc<Self>, r: Request) -> Result<Reply> {
        use Request as R;
        match r {
            R::Info => {
                let gpu = Gpu::get();
                let s = self.settings.lock().clone();
                to(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "os": std::env::consts::OS,
                    "arch": std::env::consts::ARCH,
                    "tools": ffmpeg::tools(),
                    "gpu": gpu.as_ref().ok().map(|g| json!({ "name": g.name, "backend": g.backend, "software": g.software, "maxSize": g.max_size })),
                    "gpuError": gpu.as_ref().err().map(|e| e.to_string()),
                    "whisper": transcribe::engine(Some(Path::new(&s.whisper_path))),
                    "cores": std::thread::available_parallelism().map_or(1, |n| n.get()),
                    "data": self.data,
                    "cache": self.cache(),
                    "formats": { "video": probe::VIDEO, "audio": probe::AUDIO, "image": probe::IMAGE },
                }))
            }
            R::Capabilities => to(ffmpeg::capabilities()?),
            R::Devices => to(output::devices()),
            R::SettingsGet => to(self.db.get::<Value>("settings")?),
            R::SettingsSet { value } => {
                let s: EngineSettings = serde_json::from_value(value.clone())?;
                for d in [&s.cache_dir, &s.library_dir, &s.models_dir] {
                    if !d.is_empty() {
                        std::fs::create_dir_all(d).map_err(|e| Error::Invalid(format!("The folder {d} cannot be used: {e}")))?;
                    }
                }
                self.db.set("settings", &value)?;
                if self.settings.lock().ffmpeg_dir != s.ffmpeg_dir {
                    ffmpeg::set_tools(Some(Path::new(&s.ffmpeg_dir)));
                }
                if s.workers > 0 {
                    self.jobs.set_workers(s.workers);
                }
                *self.settings.lock() = s;
                ok()
            }
            R::StateGet { key } => to(self.db.get::<Value>(&format!("ui:{key}"))?),
            R::StateSet { key, value } => {
                self.db.set(&format!("ui:{key}"), &value)?;
                ok()
            }
            R::Fonts => to(text::families()),
            R::FontAdd { path } => {
                let names = text::load_font(Path::new(&path))?;
                let d = self.data.join("fonts");
                std::fs::create_dir_all(&d)?;
                std::fs::copy(&path, d.join(Path::new(&path).file_name().ok_or_else(|| Error::Invalid("The file has no name.".into()))?))?;
                to(names)
            }

            R::Import { paths } => {
                let mut files = vec![];
                for p in &paths {
                    let p = std::path::absolute(p)?;
                    if p.is_dir() { walk(&p, 0, &mut files) } else { files.push(p) }
                }
                files.truncate(5000);
                let next = std::sync::atomic::AtomicUsize::new(0);
                let out: Mutex<Vec<Option<Value>>> = Mutex::new(vec![None; files.len()]);
                std::thread::scope(|s| {
                    for _ in 0..files.len().min(4) {
                        s.spawn(|| {
                            while let Some((i, f)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| files.get(i).map(|f| (i, f))) {
                                let r = if probe::supported(f) {
                                    probe::probe(f)
                                } else {
                                    invalid(format!("Files of the type “{}” are not supported.", probe::extension(f)))
                                };
                                out.lock()[i] = Some(match r {
                                    Ok(m) => json!({ "path": f, "media": m }),
                                    Err(e) => json!({ "path": f, "error": e.to_string() }),
                                });
                            }
                        });
                    }
                });
                to(out.into_inner())
            }
            R::Thumb { media } => Ok(Reply::Bytes(std::fs::read(derived::thumbnail(&self.cache(), &media)?)?)),
            R::StripPlan { media } => {
                let (count, every) = derived::strip_plan(&media);
                to(json!({ "count": count, "every": every }))
            }
            R::Strip { media } => Ok(Reply::Bytes(std::fs::read(derived::strip(&self.cache(), &media, &Cancel::default())?)?)),
            R::Wave { media } => {
                Ok(Reply::Bytes(std::fs::read(derived::waveform(&self.cache(), &self.store, &media, &Cancel::default(), &mut |_| {})?)?))
            }

            R::Load { project, sequence } => {
                project.validate()?;
                self.player.load(project, &sequence);
                ok()
            }
            R::Configure { config } => {
                self.player.configure(config);
                ok()
            }
            R::Play { from, rate, looped, range } => {
                self.stop_audition();
                self.player.play(from, rate, looped, range);
                ok()
            }
            R::Pause => to(self.player.pause()),
            R::Seek { time } => {
                self.player.seek(time);
                ok()
            }
            R::Status => to(self.player.status()),
            R::Picture { after } => {
                let p = self.player.picture(after, Duration::from_millis(250));
                if p.serial <= after || p.rgba.is_empty() {
                    return Ok(Reply::Bytes(vec![]));
                }
                // 32 bytes of numbers, then the pixels
                let mut b = Vec::with_capacity(32 + p.rgba.len());
                b.extend(p.serial.to_le_bytes());
                b.extend(p.time.to_le_bytes());
                b.extend(p.w.to_le_bytes());
                b.extend(p.h.to_le_bytes());
                b.extend([0; 8]);
                b.extend(&p.rgba);
                Ok(Reply::Bytes(b))
            }
            R::Boxes { time } => to(self.player.boxes(time)?),
            R::Sheet { project, sequence, times, width, height } => {
                Ok(Reply::Bytes(self.sheet(&project, &sequence, &times, width, height, &Options::default())?))
            }
            R::Still { project, sequence, time, path } => {
                let (w, h) = (project.settings.width, project.settings.height);
                std::fs::write(path, self.sheet(&project, &sequence, &[time], w, h, &Options { strict: true, ..Default::default() })?)?;
                ok()
            }

            R::Jobs => to(self.jobs.list()),
            R::JobCancel { id } => {
                self.jobs.cancel(id);
                ok()
            }
            R::JobClear { id } => {
                self.jobs.clear(id);
                ok()
            }

            R::Export { project, sequence, settings } => {
                project.validate()?;
                let title =
                    format!("Exporting {}", Path::new(&settings.path).file_name().and_then(|n| n.to_str()).unwrap_or(&project.name));
                self.job("export", title, move |e, h| {
                    let r = export::run(&project, &sequence, &settings, &e.store, e.memory(), h)?;
                    let v = serde_json::to_value(&r)?;
                    e.db.exec(
                        "INSERT INTO exports (project, path, at, info) VALUES (?1, ?2, ?3, ?4)",
                        params![project.name, r.path, now(), v.to_string()],
                    )?;
                    Ok(v)
                })
            }
            R::Exports => {
                let r = self.db.rows("SELECT project, path, at, info FROM exports ORDER BY at DESC LIMIT 100", [], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))
                })?;
                to(r.into_iter().map(|(project, path, at, info)| json!({ "project": project, "exists": Path::new(&path).exists(), "path": path, "at": at, "info": serde_json::from_str::<Value>(&info).unwrap_or_default() })).collect::<Vec<_>>())
            }
            R::Proxy { media, height } => self.job("proxy", format!("Proxy of {}", media.name), move |e, h| {
                to_value(derived::proxy(&e.cache(), &media, height, &h.cancel, |x| h.progress(x, "Writing a small copy"))?)
            }),
            R::Beats { media } => self.job("beats", format!("Finding beats in {}", media.name), move |e, h| {
                to_value(analyze::beats(&*e.sound(&media, h)?, &h.cancel)?)
            }),
            R::Silence { media, threshold, min } => self.job("silence", format!("Finding silence in {}", media.name), move |e, h| {
                to_value(analyze::silence(&*e.sound(&media, h)?, threshold.clamp(-90.0, -5.0), min.max(0.05), &h.cancel)?)
            }),
            R::Scenes { media, threshold } => self.job("scenes", format!("Finding cuts in {}", media.name), move |_, h| {
                let total = seconds(media.duration);
                to_value(analyze::scenes(Path::new(&media.path), threshold.clamp(0.02, 1.0), &h.cancel, |x| {
                    h.progress(x / total, "Comparing pictures")
                })?)
            }),
            R::Loudness { media, from, to } => self.job("loudness", format!("Measuring {}", media.name), move |_, h| {
                to_value(analyze::loudness(Path::new(&media.path), seconds(from), seconds(to - from), &h.cancel)?)
            }),
            R::Transcribe { media, from, to, options } => {
                let program = transcribe::engine(Some(Path::new(&self.settings.lock().whisper_path))).ok_or_else(|| Error::Unavailable("whisper.cpp is not installed. Install it (for example with “brew install whisper-cpp”), or choose the whisper-cli program in the settings.".into()))?;
                let model = ai::need(&self.models(), &options.model)?;
                self.job("captions", format!("Captions for {}", media.name), move |_, h| {
                    to_value(transcribe::transcribe(&program, &model, &media, from, to, &options, h)?)
                })
            }
            R::Cutout { media, from, to } => {
                let model = ai::need(&self.models(), "u2netp")?;
                self.job("cutout", format!("Removing the background of {}", media.name), move |e, h| {
                    to_value(segment::cutout(&e.cache(), &model, &media, from, to, h)?)
                })
            }
            R::Track { media, region, from, to } => {
                self.job("track", format!("Tracking in {}", media.name), move |_, h| to_value(track::track(&media, region, from, to, h)?))
            }
            R::Reframe { media, from, to } => {
                let model = ai::need(&self.models(), "u2netp")?;
                self.job("reframe", format!("Reframing {}", media.name), move |_, h| {
                    to_value(segment::centers(&model, &media, from, to, h)?)
                })
            }
            R::Stabilize { media, strength } => self.job("stabilize", format!("Stabilizing {}", media.name), move |e, h| {
                // Not in the cache, because the project refers to the result.
                let (p, method) = ai::stabilize::stabilize(&e.data.join("stabilized"), &media, strength, h)?;
                Ok(json!({ "media": probe::probe(&p)?, "method": method }))
            }),
            R::Models => {
                let d = self.models();
                to(ai::MODELS
                    .iter()
                    .map(|m| Ok(json!({ "model": m, "installed": ai::path(&d, m).is_file() })))
                    .collect::<Result<Vec<_>>>()?)
            }
            R::ModelInstall { id } => {
                let m = ai::model(&id)?;
                self.job("model", format!("Downloading {}", m.name), move |e, h| to_value(ai::install(&e.models(), &id, h)?))
            }
            R::ModelImport { id, path } => {
                self.job("model", "Checking the model".into(), move |e, h| to_value(ai::import(&e.models(), &id, Path::new(&path), h)?))
            }
            R::ModelRemove { id } => {
                let p = ai::path(&self.models(), ai::model(&id)?);
                if p.is_file() {
                    std::fs::remove_file(p)?;
                }
                ok()
            }

            R::CaptionsRead { path } => {
                if std::fs::metadata(&path)?.len() > 20 << 20 {
                    return invalid("Subtitle files may be up to 20 MB.");
                }
                to(captions::parse(&String::from_utf8_lossy(&std::fs::read(path)?))?)
            }
            R::CaptionsWrite { path, cues } => {
                std::fs::write(
                    &path,
                    if path.to_lowercase().ends_with(".vtt") { captions::to_vtt(&cues) } else { captions::to_srt(&cues) },
                )?;
                ok()
            }

            R::ProjectSave { mut project, path } => {
                self.files().save(&mut project, Path::new(&path))?;
                self.cover(&project, &path);
                to(project)
            }
            R::ProjectOpen { path } => to(self.files().open(Path::new(&path))?),
            R::ProjectAutosave { project, path } => {
                self.files().autosave(&project, path.as_deref())?;
                ok()
            }
            R::ProjectDiscard { id } => {
                self.files().discard(&id)?;
                ok()
            }
            R::ProjectRecoverable => to(self.files().recoverable()),
            R::ProjectRecover { id } => to(self.files().recover(&id)?),
            R::ProjectRecent => {
                let r = self.db.rows("SELECT path, id, name, opened, info FROM recent ORDER BY opened DESC LIMIT 40", [], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                })?;
                to(r.into_iter().map(|(path, id, name, opened, info)| json!({ "exists": Path::new(&path).is_file(), "path": path, "id": id, "name": name, "opened": opened, "info": serde_json::from_str::<Value>(&info).unwrap_or_default() })).collect::<Vec<_>>())
            }
            R::ProjectForget { path } => {
                self.db.exec("DELETE FROM recent WHERE path = ?1", [path])?;
                ok()
            }
            R::ProjectBackups { id } => to(self.files().backup_list(&id)),
            R::ProjectRelink { media, folder } => self
                .job("relink", "Looking for missing files".into(), move |_, h| to_value(project::relink(&media, Path::new(&folder), h)?)),
            R::ProjectArchive { project, path } => self.job("archive", format!("Packing {}", project.name), move |_, h| {
                to_value(project::archive(&project, Path::new(&path), h)?)
            }),
            R::ProjectUnarchive { path, folder } => self.job("archive", "Unpacking a project".into(), move |_, h| {
                to_value(project::unarchive(Path::new(&path), Path::new(&folder), h)?)
            }),
            R::ProjectCredits { project } => to(library::attribution(&project)),
            R::ProjectCreditsSave { project, path } => {
                if !path.to_lowercase().ends_with(".txt") {
                    return invalid("Credits are saved as a text file.");
                }
                std::fs::write(path, library::attribution(&project))?;
                ok()
            }
            R::ProjectCover { path } => Ok(Reply::Bytes(std::fs::read(self.cover_path(&path)).unwrap_or_default())),

            R::LibraryList => to(self.library().list()?),
            R::LibraryFetch { url } => {
                self.job("catalog", "Loading the catalog".into(), move |e, h| to_value(e.library().fetch_catalog(&url, &h.cancel)?))
            }
            R::LibraryPreview { id } => {
                self.job("preview", "Loading a preview".into(), move |e, h| to_value(e.library().preview(&id, &e.cache(), h)?))
            }
            R::LibraryDownload { id } => {
                self.job("download", format!("Downloading {id}"), move |e, h| to_value(e.library().download(&id, h)?))
            }
            R::PackDownload { id } => {
                self.job("download", format!("Downloading {id}"), move |e, h| to_value(e.library().download_pack(&id, h)?))
            }
            R::PackInspect { path } => to(Library::inspect(Path::new(&path))?),
            R::PackInstall { path } => self.job("pack", "Installing a pack".into(), move |e, h| {
                let p = e.library().install(Path::new(&path), &h.cancel, &mut |x| h.progress(x, "Checking files"))?;
                Ok(json!({ "id": p.id, "name": p.name, "assets": p.assets.len() }))
            }),
            R::PackBuild { pack, files, path } => self.job("pack", format!("Building {}", pack.name), move |e, h| {
                let (mut pack, mut files) = (pack, files);
                let own = tempfile::tempdir()?;
                for (i, (a, f)) in pack.assets.iter_mut().zip(&mut files).enumerate() {
                    if a.kind == "preset" {
                        // Presets of the user come by identifier and become a file here.
                        let p = e
                            .presets()?
                            .into_iter()
                            .find(|p| p["id"] == f.as_str())
                            .ok_or_else(|| Error::NotFound(format!("The preset {}", a.name)))?;
                        let t = own.path().join(format!("{i}.json"));
                        std::fs::write(
                            &t,
                            serde_json::to_string_pretty(
                                &json!({ "format": library::Shared::FORMAT, "kind": p["kind"], "name": a.name, "body": p["body"] }),
                            )?,
                        )?;
                        *f = t.to_string_lossy().into();
                    }
                    if matches!(a.kind.as_str(), "preset" | "lut") {
                        a.format = probe::extension(Path::new(f));
                        continue;
                    }
                    let m = probe::probe(Path::new(f))?;
                    a.duration = seconds(m.duration);
                    a.format = probe::extension(Path::new(f));
                    a.preview = coarse(&*e.sound(&m, h)?, &h.cancel)?;
                }
                let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
                to_value(library::build_pack(pack, &files, Path::new(&path), &h.cancel)?.assets.len())
            }),
            R::LibraryRemove { pack, asset, force } => to(self.library().remove(pack.as_deref(), asset.as_deref(), force)?),
            R::LibraryMedia { id } => {
                let (a, p) = self
                    .library()
                    .installed()?
                    .into_iter()
                    .find(|(a, p)| a.id == id && p.is_file())
                    .ok_or_else(|| Error::NotFound(format!("The asset {id}")))?;
                let mut m = probe::probe(&p)?;
                m.name = a.name.clone();
                m.asset = Some(crate::model::AssetRef {
                    id: a.id.clone(),
                    pack: a.pack.clone(),
                    sha256: a.sha256.clone(),
                    license: a.license.id.clone(),
                    author: a.author.clone(),
                    attribution: a.license.attribution.clone(),
                    redistribution: a.license.redistribution,
                });
                self.db.touch("asset", &a.id)?;
                to(m)
            }
            R::Sticker { id } => {
                let s = crate::defs::STICKERS.iter().find(|s| s.id == id).ok_or_else(|| Error::NotFound(format!("The sticker {id}")))?;
                let f = self.data.join("stickers").join(format!("{}.svg", s.id));
                std::fs::create_dir_all(f.parent().expect("in the data folder"))?;
                std::fs::write(&f, &s.svg)?;
                let mut m = probe::probe(&f)?;
                m.name = s.name.clone();
                m.asset = Some(crate::model::AssetRef {
                    id: format!("sticker-{}", s.id),
                    pack: "stickers".into(),
                    sha256: String::new(),
                    license: "MIT".into(),
                    author: "BakuEdit".into(),
                    attribution: String::new(),
                    redistribution: true,
                });
                to(m)
            }
            R::Favorites => to(self.db.favorites()?),
            R::Favorite { kind, id, on } => {
                self.db.favorite(&kind, &id, on)?;
                ok()
            }
            R::Used { kind } => to(self.db.recently_used(&kind)?),
            R::Audition { path, from } => self.audition(&path, from),
            R::AuditionStop => {
                self.stop_audition();
                ok()
            }
            R::AuditionStatus => {
                let mut g = self.audition.lock();
                let v = g.as_ref().map(|Hold(a)| {
                    let at = a.start + a.out.queue.played.load(Ordering::Acquire) as i64;
                    (json!({ "path": a.path, "time": from_samples(at.min(a.length), RATE), "duration": from_samples(a.length, RATE), "loaded": a.fed.load(Ordering::Relaxed) }), at >= a.length)
                });
                if v.as_ref().is_some_and(|x| x.1) {
                    *g = None;
                }
                to(v.map(|x| x.0))
            }

            R::Templates => {
                let brief = |t: &Template, own: bool| {
                    let s = &t.project.settings;
                    json!({
                        "id": t.id, "name": t.name, "description": t.description, "category": t.category, "tags": t.tags, "author": t.author, "version": t.version, "license": t.license,
                        "audio": t.audio, "width": s.width, "height": s.height, "own": own,
                        "duration": t.project.root_sequence().map_or(0, |q| q.duration()),
                        "slots": t.project.media.iter().filter(|m| m.placeholder.is_some()).count(),
                        "fields": t.project.sequences.iter().flat_map(|q| &q.tracks).flat_map(|k| &k.clips).filter(|c| c.field.is_some()).count(),
                    })
                };
                let mut out: Vec<Value> = template::ALL.iter().map(|t| brief(t, false)).collect();
                for p in self.db.rows("SELECT path FROM templates ORDER BY added DESC", [], |r| r.get::<_, String>(0))? {
                    match template::load(Path::new(&p)) {
                        Ok(t) => out.push(brief(&t, true)),
                        Err(e) => log::warn!("template {p}: {e}"),
                    }
                }
                to(out)
            }
            R::TemplateGet { id } => to(self.template(&id)?),
            R::TemplateInstall { path } => to(self.add_template(Path::new(&path))?),
            R::TemplateRemove { id } => {
                let p = self.db.rows("SELECT path FROM templates WHERE id = ?1", [&id], |r| r.get::<_, String>(0))?;
                self.db.exec("DELETE FROM templates WHERE id = ?1", [&id])?;
                for p in p.iter().filter(|p| Path::new(p).starts_with(self.data.join("templates"))) {
                    std::fs::remove_dir_all(p)?;
                }
                ok()
            }
            R::TemplateExport { template: t, path } => {
                template::export(&t, Path::new(&path), &Cancel::default())?;
                ok()
            }
            R::TemplateSave { template: t } => {
                let d = tempfile::tempdir()?;
                let f = d.path().join("new.bakutemplate");
                template::export(&t, &f, &Cancel::default())?;
                to(self.add_template(&f)?)
            }
            R::TemplateCover { id } => {
                let t = self.template(&id)?;
                let key = probe::hex(&<sha2::Sha256 as sha2::Digest>::digest(serde_json::to_vec(&t)?)[..12]);
                let f = self.cache().join("covers").join(format!("t-{key}.png"));
                if !f.is_file() {
                    std::fs::create_dir_all(f.parent().expect("in the cache"))?;
                    std::fs::write(&f, self.template_sheet(&t, 1, 320)?)?;
                }
                Ok(Reply::Bytes(std::fs::read(f)?))
            }

            R::Presets => to(self.presets()?),
            R::PresetSave { id, kind, name, body } => {
                self.db.exec(
                    "INSERT INTO presets VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET name = excluded.name, body = excluded.body",
                    params![id, kind, name, body.to_string(), now()],
                )?;
                ok()
            }
            R::PresetRemove { id } => {
                self.db.exec("DELETE FROM presets WHERE id = ?1", [id])?;
                ok()
            }

            R::RecordSources => to(crate::record::sources()?),
            R::RecordStart { kind, source, fps, microphone } => {
                self.recording.start(&kind, &source, fps, microphone.as_deref(), &self.data.join("recordings"))?;
                ok()
            }
            R::RecordState => to(self.recording.state()),
            R::RecordStop => to(self.recording.stop()?),

            R::Storage => {
                let c = self.cache();
                let mut m: HashMap<&str, u64> = ["sound", "thumbs", "strips", "waves", "proxies", "masks", "previews", "covers"]
                    .into_iter()
                    .map(|k| (k, size_of(&c.join(k))))
                    .collect();
                m.insert("library", size_of(&self.library().dir));
                m.insert("models", size_of(&self.models()));
                m.insert("recordings", size_of(&self.data.join("recordings")));
                m.insert("stabilized", size_of(&self.data.join("stabilized")));
                m.insert("backups", size_of(&self.data.join("backups")));
                to(m)
            }
            R::StorageClear { what } => {
                // Recordings, stabilized copies and backups may be the only ones, so they are not part of the cache.
                let all = ["sound", "thumbs", "strips", "waves", "proxies", "masks", "previews", "covers"];
                for k in all.iter().filter(|k| what == "all" && !matches!(**k, "proxies" | "masks") || **k == what) {
                    let d = self.cache().join(k);
                    if d.is_dir() {
                        std::fs::remove_dir_all(d)?;
                    }
                }
                self.store.forget();
                ok()
            }
        }
    }

    /// Presets of the user, then those from installed packs
    fn presets(&self) -> Result<Vec<Value>> {
        let r = self.db.rows("SELECT id, kind, name, body FROM presets ORDER BY added", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        })?;
        let mut l: Vec<Value> = r.into_iter().map(|(id, kind, name, body)| json!({ "id": id, "kind": kind, "name": name, "body": serde_json::from_str::<Value>(&body).unwrap_or_default() })).collect();
        for (a, f) in self.library().installed()?.into_iter().filter(|(a, _)| a.kind == "preset") {
            match std::fs::read_to_string(&f).map_err(Error::from).and_then(|s| library::Shared::parse(&s)) {
                Ok(p) => l.push(json!({ "id": format!("pack:{}", a.id), "kind": p.kind, "name": p.name, "body": p.body, "pack": a.pack })),
                Err(e) => log::warn!("the preset {} cannot be read: {e}", a.id),
            }
        }
        Ok(l)
    }
    pub fn template_sheet(&self, t: &Template, frames: usize, long: u32) -> Result<Vec<u8>> {
        let s = &t.project.settings;
        let k = long as f64 / s.width.max(s.height) as f64;
        let (w, h) = (((s.width as f64 * k) as u32).max(2), ((s.height as f64 * k) as u32).max(2));
        let d = t.project.root_sequence()?.duration();
        let times: Vec<Ticks> = if frames == 1 {
            vec![if t.poster > 0 { t.poster.min(d - 1) } else { d / 3 }]
        } else {
            (0..frames).map(|i| d * (2 * i as i64 + 1) / (2 * frames as i64)).collect()
        };
        self.sheet(&t.project, &t.project.root, &times, w, h, &Options::default())
    }

    fn template(&self, id: &str) -> Result<Template> {
        if let Some(t) = template::ALL.iter().find(|t| t.id == id) {
            return Ok(t.clone());
        }
        let p = self
            .db
            .rows("SELECT path FROM templates WHERE id = ?1", [id], |r| r.get::<_, String>(0))?
            .into_iter()
            .next()
            .ok_or_else(|| Error::NotFound(format!("The template {id}")))?;
        let mut t = template::load(Path::new(&p))?;
        // Library assets are referenced by identifier. What is not installed becomes a slot, so nothing is silently lost.
        let have: HashMap<String, PathBuf> = self.library().installed()?.into_iter().map(|(a, p)| (a.id, p)).collect();
        for m in &mut t.project.media {
            if let Some(a) = &m.asset {
                match have.get(&a.id).filter(|p| p.is_file()) {
                    Some(p) => m.path = p.to_string_lossy().into_owned(),
                    None => m.placeholder = Some(m.name.clone()),
                }
            }
        }
        Ok(t)
    }
    fn add_template(&self, from: &Path) -> Result<String> {
        let d = self.data.join("templates");
        let s = Library::check_template_id(from)?;
        if template::ALL.iter().any(|t| t.id == s) {
            return invalid("A built-in template already uses this identifier.");
        }
        let (t, home) = template::install(from, &d, &Cancel::default())?;
        self.db.exec(
            "INSERT INTO templates VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO UPDATE SET path = excluded.path, info = excluded.info",
            params![t.id, home.to_string_lossy(), t.name, now()],
        )?;
        Ok(t.id)
    }

    fn sound(&self, m: &Media, h: &Handle) -> Result<Arc<crate::audio::store::Pcm>> {
        if !m.has_audio {
            return invalid(format!("{} has no sound.", m.name));
        }
        self.store.base(m, &h.cancel, &mut |x| h.progress(x * 0.8, "Decoding"))
    }

    fn cover_path(&self, path: &str) -> PathBuf {
        self.data.join("covers").join(format!("{}.png", probe::hex(&<sha2::Sha256 as sha2::Digest>::digest(path)[..12])))
    }
    /// A picture for the start page, drawn in the background
    fn cover(self: &Arc<Self>, p: &Project, path: &str) {
        let (me, p, to) = (self.clone(), p.clone(), self.cover_path(path));
        std::thread::spawn(move || {
            let r = (|| {
                let q = p.root_sequence()?;
                let k = 320.0 / p.settings.width.max(p.settings.height) as f64;
                let (w, h) = ((p.settings.width as f64 * k) as u32, (p.settings.height as f64 * k) as u32);
                let png = me.sheet(&p, &q.id, &[q.duration() / 4], w.max(2), h.max(2), &Options { proxies: true, ..Default::default() })?;
                std::fs::create_dir_all(to.parent().expect("in the data folder"))?;
                Ok::<_, Error>(std::fs::write(&to, png)?)
            })();
            if let Err(e) = r {
                log::warn!("project picture: {e}");
            }
        });
    }

    fn stop_audition(&self) {
        if let Some(Hold(a)) = self.audition.lock().take() {
            a.stop.store(true, Ordering::Release);
        }
    }
    fn audition(&self, path: &str, from: f64) -> Result<Reply> {
        self.stop_audition();
        self.player.pause();
        let m = probe::probe(Path::new(path))?;
        if !m.has_audio {
            return invalid("This file has no sound.");
        }
        let pcm = self.store.base(&m, &Cancel::default(), &mut |_| {})?;
        let out = output::Output::open("")?;
        let start = to_samples(crate::time::from_seconds(from.max(0.0)), RATE).min(pcm.frames);
        let (stop, fed) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicI64::new(start)));
        let (q, s, f, length) = (out.queue.clone(), stop.clone(), fed.clone(), pcm.frames);
        std::thread::spawn(move || {
            let mut b = vec![[0.0; 2]; 4096];
            let mut at = start;
            while !s.load(Ordering::Acquire) && at < length + RATE as i64 {
                if q.len() > RATE as usize / 2 {
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
                if pcm.read(at, &mut b).is_err() {
                    break;
                }
                q.push(&b);
                q.running.store(true, Ordering::Release);
                at += b.len() as i64;
                f.store(at, Ordering::Relaxed);
            }
        });
        *self.audition.lock() = Some(Hold(Audition { path: path.into(), length, start, out, stop, fed }));
        to(m.duration)
    }

    /// Deletes the files that were not used for the longest time until the cache fits its limit.
    pub fn prune(&self) -> Result<u64> {
        let gb = self.settings.lock().cache_limit;
        let limit = ((if gb > 0.0 { gb } else { 20.0 }) * 1e9) as u64;
        let mut files = vec![];
        let mut stack: Vec<PathBuf> =
            ["sound", "thumbs", "strips", "waves", "previews", "covers", "proxies"].iter().map(|k| self.cache().join(k)).collect();
        while let Some(d) = stack.pop() {
            for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let Ok(m) = f.metadata() else { continue };
                if m.is_dir() { stack.push(f.path()) } else { files.push((m.accessed().or(m.modified()).ok(), m.len(), f.path())) }
            }
        }
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        let before = total;
        files.sort();
        for (_, n, p) in files {
            if total <= limit {
                break;
            }
            if std::fs::remove_file(p).is_ok() {
                total -= n;
            }
        }
        Ok(before - total)
    }

    pub fn shutdown(&self) {
        self.jobs.cancel_all();
        self.stop_audition();
        drop(self.recording.stop());
        self.player.stop();
    }
}

impl Library<'_> {
    fn check_template_id(p: &Path) -> Result<String> {
        let mut z = crate::zipsafe::Archive::open(p, crate::zipsafe::PACK, &["*"])?;
        let t: Template = serde_json::from_str(&z.text("template.json")?)?;
        t.check()?;
        Ok(t.id)
    }
}

fn to_value(v: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(v)?)
}

/// 120 steps from 0 to 99
pub fn coarse(pcm: &crate::audio::store::Pcm, cancel: &Cancel) -> Result<Vec<u8>> {
    let w = analyze::waveform(pcm, cancel)?;
    let n = w.len() / 2;
    let top = w.iter().map(|v| v.unsigned_abs()).max().unwrap_or(1).max(1) as f64;
    Ok((0..120)
        .map(|i| {
            w[(i * n / 120) * 2..(((i + 1) * n / 120).max(i * n / 120 + 1)).min(n) * 2].iter().map(|v| v.unsigned_abs()).max().unwrap_or(0)
                as f64
                / top
                * 99.0
        })
        .map(|v| v as u8)
        .collect())
}

fn walk(d: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let mut l: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().collect();
    l.sort_by_key(|f| f.file_name());
    for f in l {
        if f.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        match f.file_type() {
            Ok(t) if t.is_dir() && depth < 8 => walk(&f.path(), depth + 1, out),
            Ok(t) if t.is_file() && probe::supported(&f.path()) => out.push(f.path()),
            _ => {}
        }
    }
}

fn size_of(d: &Path) -> u64 {
    std::fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| match f.metadata() {
            Ok(m) if m.is_dir() => size_of(&f.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}
