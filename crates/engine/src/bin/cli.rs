//! Command line companion: renders projects without a window, checks contributed files and measures speed.

use bakuedit_engine::{
    api::{Engine, Reply, Request},
    audio::store::Store,
    export, ffmpeg,
    gpu::Gpu,
    jobs::{Cancel, Jobs, State},
    library::{Catalog, Library},
    media::probe,
    model::*,
    project::Files,
    scene::{Options, Renderer},
    template::{self, Template},
    time::{Rate, TICKS_PER_SECOND as SEC},
};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

const HELP: &str = "bakuedit-cli — BakuEdit without a window

  info                                 Tools, graphics and encoders of this computer
  render <project> <file> [json]       Export a project. The JSON overrides export settings,
                                       for example '{\"width\":1280,\"height\":720,\"hardware\":true}'
  sheet <project|template> <png> [n]   Draw n frames side by side
  check <file or folder>...            Check templates, packs and catalogs
  export-templates <folder> [seconds]  Export every built-in template and check the result
  bench [json file]                    Measure speed with generated material
";

type R<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let s: Vec<&str> = a.iter().map(String::as_str).collect();
    let r = match s[..] {
        ["info"] => info(),
        ["render", p, out] => render(p, out, "{}"),
        ["render", p, out, o] => render(p, out, o),
        ["sheet", p, out] => sheet(p, out, 6),
        ["sheet", p, out, n] => n.parse().map_err(Into::into).and_then(|n| sheet(p, out, n)),
        ["check", ref l @ ..] if !l.is_empty() => check(l),
        ["export-templates", d] => templates(Path::new(d), 0.0),
        ["export-templates", d, n] => n.parse().map_err(Into::into).and_then(|n| templates(Path::new(d), n)),
        ["bench"] => bench(None),
        ["bench", f] => bench(Some(f)),
        _ => {
            print!("{HELP}");
            return if s.is_empty() || s[0] == "help" || s[0] == "--help" { ExitCode::SUCCESS } else { ExitCode::from(2) };
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

struct Temp {
    dir: tempfile::TempDir,
}
impl Temp {
    fn new() -> R<Temp> {
        Ok(Temp { dir: tempfile::tempdir()? })
    }
    fn engine(&self) -> R<Arc<Engine>> {
        Ok(Engine::new(&self.dir.path().join("data"), &self.dir.path().join("cache"), vec![])?)
    }
}

fn info() -> R<()> {
    let t = Temp::new()?;
    let e = t.engine()?;
    for r in [Request::Info, Request::Capabilities, Request::Devices] {
        if let Reply::Json(v) = e.handle(r)? {
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
    }
    Ok(())
}

/// The project, and the folder that must exist as long as it is used
fn open(p: &str) -> R<(Project, Option<Temp>)> {
    if p.ends_with(".bakutemplate") {
        let t = Temp::new()?;
        let (_, home) = template::install(Path::new(p), t.dir.path(), &Cancel::default())?;
        return Ok((template::load(&home)?.project, Some(t)));
    }
    if let Some(t) = template::ALL.iter().find(|t| t.id == p) {
        return Ok((t.project.clone(), None));
    }
    let t = Temp::new()?;
    let db = bakuedit_engine::db::Db::open(&t.dir.path().join("x.db"))?;
    let o = Files { db: &db, data: t.dir.path().into() }.open(Path::new(p))?;
    if !o.missing.is_empty() {
        return Err(format!("Media is missing: {}", serde_json::to_string(&o.missing)?).into());
    }
    Ok((o.project, None))
}

fn run_export(p: &Project, s: export::Settings, store: &Arc<Store>, quiet: bool) -> R<export::Report> {
    let jobs = Jobs::new(2);
    let (p, store) = (p.clone(), store.clone());
    let id = jobs.start("export", "export", move |h| Ok(serde_json::to_value(export::run(&p, &p.root, &s, &store, 512, h)?)?));
    let mut last = Instant::now();
    loop {
        let j = jobs.get(id).ok_or("the job disappeared")?;
        match j.state {
            State::Queued | State::Running => {
                if !quiet && last.elapsed() > Duration::from_secs(1) {
                    last = Instant::now();
                    eprintln!("{:5.1} %  {}", j.progress.unwrap_or(0.0) * 100.0, j.detail);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            State::Done => return Ok(serde_json::from_value(j.result)?),
            _ => return Err(j.error.unwrap_or_else(|| "cancelled".into()).into()),
        }
    }
}

fn render(p: &str, out: &str, over: &str) -> R<()> {
    let (p, _files) = open(p)?;
    let mut v = serde_json::to_value(export::Settings {
        path: out.into(),
        width: p.settings.width,
        height: p.settings.height,
        fps: p.settings.fps,
        ..Default::default()
    })?;
    if let Some(x) = Path::new(out).extension().and_then(|x| x.to_str()) {
        v["format"] = json!(x);
        if x == "webm" {
            (v["video"], v["audio"]) = (json!("vp9"), json!("opus"));
        }
    }
    for (k, x) in serde_json::from_str::<serde_json::Map<String, Value>>(over)? {
        if v.get(&k).is_none() {
            return Err(format!("There is no export setting “{k}”.").into());
        }
        v[k] = x;
    }
    let t = Temp::new()?;
    let r = run_export(&p, serde_json::from_value(v)?, &Arc::new(Store::new(t.dir.path().join("sound"))), false)?;
    println!("{}", serde_json::to_string_pretty(&r)?);
    Ok(())
}

fn sheet(p: &str, out: &str, n: usize) -> R<()> {
    let (p, _files) = open(p)?;
    let t = Temp::new()?;
    let tpl = Template { project: p, ..Default::default() };
    std::fs::write(out, t.engine()?.template_sheet(&tpl, n.clamp(1, 30), 480)?)?;
    Ok(())
}

fn check(l: &[&str]) -> R<()> {
    let mut files: Vec<PathBuf> = vec![];
    for p in l.iter().map(PathBuf::from) {
        if p.is_dir() {
            files.extend(std::fs::read_dir(&p)?.flatten().map(|f| f.path()).filter(|f| f.is_file()));
        } else {
            files.push(p);
        }
    }
    files.sort();
    let (mut good, mut bad) = (0, 0);
    let t = Temp::new()?;
    for f in files {
        let r: R<String> = match probe::extension(&f).as_str() {
            "bakutemplate" => (|| {
                let (t2, home) = template::install(&f, t.dir.path(), &Cancel::default())?;
                draw(&template::load(&home)?)?;
                Ok(format!("template {} {}", t2.id, t2.version))
            })(),
            "bakupack" => (|| {
                // Installing checks every checksum, license and file type.
                let db = bakuedit_engine::db::Db::open(&t.dir.path().join("packs.db"))?;
                let p = Library { db: &db, dir: t.dir.path().join("library") }.install(&f, &Cancel::default(), &mut |_| {})?;
                Ok(format!("pack {} {}, {} assets", p.id, p.version, p.assets.len()))
            })(),
            "json" => (|| {
                let s = std::fs::read_to_string(&f)?;
                let v: Value = serde_json::from_str(&s)?;
                if v.is_array() {
                    let l: Vec<Template> = serde_json::from_value(v)?;
                    for t in &l {
                        t.check()?;
                        draw(t)?;
                    }
                    return Ok(format!("{} templates", l.len()));
                }
                let c = Catalog::parse(&s)?;
                Ok(format!("catalog, {} assets in {} packs", c.assets.len(), c.packs.len()))
            })(),
            _ => continue,
        };
        match r {
            Ok(m) => {
                good += 1;
                println!("ok    {}: {m}", f.display());
            }
            Err(e) => {
                bad += 1;
                println!("WRONG {}: {e}", f.display());
            }
        }
    }
    if bad > 0 || good == 0 { Err(format!("{good} good, {bad} wrong").into()) } else { Ok(()) }
}
/// Five frames without a warning
fn draw(t: &Template) -> R<()> {
    let mut r = Renderer::new(64 << 20, false)?;
    let (p, s) = (&t.project, &t.project.settings);
    let k = 480.0 / s.width.max(s.height) as f64;
    let d = p.root_sequence()?.duration();
    for i in 0..5 {
        r.pixels(p, &p.root, d * (2 * i + 1) / 10, (s.width as f64 * k) as u32, (s.height as f64 * k) as u32, &Options::default())?;
        if let Some(w) = r.warnings.first() {
            return Err(format!("{}: {w}", t.name).into());
        }
    }
    Ok(())
}

fn templates(dir: &Path, seconds: f64) -> R<()> {
    std::fs::create_dir_all(dir)?;
    let t = Temp::new()?;
    let store = Arc::new(Store::new(t.dir.path().join("sound")));
    let mut bad = 0;
    for t in template::ALL.iter() {
        let s = &t.project.settings;
        let k = 640.0 / s.width.max(s.height) as f64;
        let even = |v: u32| ((v as f64 * k) as u32) & !1;
        let whole = t.project.root_sequence()?.duration();
        let end = if seconds > 0.0 { whole.min((seconds * SEC as f64) as i64) } else { whole };
        let out = export::Settings {
            path: dir.join(format!("{}.mp4", t.id)).to_string_lossy().into(),
            width: even(s.width),
            height: even(s.height),
            fps: s.fps,
            start: Some(0),
            end: Some(end),
            ..Default::default()
        };
        let r = (|| -> R<String> {
            let r = run_export(&t.project, out, &store, true)?;
            let m = probe::probe(Path::new(&r.path))?;
            let want = s.fps.frames_in(end);
            if r.frames != want || (m.duration - end).abs() > SEC / 10 {
                return Err(format!(
                    "{} frames and {:.2} s instead of {want} and {:.2} s",
                    r.frames,
                    m.duration as f64 / SEC as f64,
                    end as f64 / SEC as f64
                )
                .into());
            }
            Ok(format!("{} frames in {:.1} s", r.frames, r.seconds))
        })();
        match r {
            Ok(m) => println!("ok    {}: {m}", t.id),
            Err(e) => {
                bad += 1;
                println!("WRONG {}: {e}", t.id);
            }
        }
    }
    println!("{} templates, {bad} wrong", template::ALL.len());
    if bad > 0 { Err("Not every template can be exported.".into()) } else { Ok(()) }
}

fn bench(out: Option<&str>) -> R<()> {
    let mut rows: Vec<(String, f64, &str)> = vec![];
    eprintln!("Library and templates …");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let all: Vec<PathBuf> = std::fs::read_dir(root.join("release/audio"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|f| probe::extension(f) == "bakupack")
        .collect();
    let packs = if all.is_empty() { vec![root.join("assets/audio/essentials.bakupack")] } else { all };
    let home = Temp::new()?;
    {
        std::fs::create_dir_all(home.dir.path().join("data"))?;
        let db = bakuedit_engine::db::Db::open(&home.dir.path().join("data/bakuedit.db"))?;
        for p in packs.iter().filter(|p| p.is_file()) {
            Library { db: &db, dir: home.dir.path().join("data/library") }.install(p, &Cancel::default(), &mut |_| {})?;
        }
    }
    let t0 = Instant::now();
    let e = home.engine()?;
    rows.push(("Start the engine".into(), t0.elapsed().as_secs_f64() * 1000.0, "ms"));
    let t0 = Instant::now();
    if let Reply::Json(v) = e.handle(Request::LibraryList)? {
        rows.push((
            format!("List a library of {} sounds", v["assets"].as_array().map_or(0, Vec::len)),
            t0.elapsed().as_secs_f64() * 1000.0,
            "ms",
        ));
    }
    let t0 = Instant::now();
    e.handle(Request::Templates)?;
    rows.push((format!("List {} templates", template::ALL.len()), t0.elapsed().as_secs_f64() * 1000.0, "ms"));
    let t0 = Instant::now();
    e.handle(Request::TemplateCover { id: template::ALL[0].id.clone() })?;
    rows.push(("Draw the cover of a template".into(), t0.elapsed().as_secs_f64() * 1000.0, "ms"));

    let t = Temp::new()?;
    let make = |name: &str, args: &[&str]| -> R<Media> {
        let p = t.dir.path().join(name);
        let o = ffmpeg::command(&ffmpeg::ffmpeg()?).args(["-y", "-v", "error"]).args(args).arg(&p).output()?;
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).into_owned().into());
        }
        let mut m = probe::probe(&p)?;
        m.id = name.into();
        Ok(m)
    };
    eprintln!("Making test material …");
    let video = |size: &str, rate: u32| {
        vec![
            "-f".to_string(),
            "lavfi".into(),
            "-i".into(),
            format!("testsrc2=s={size}:r={rate}:d=12"),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "sine=f=300:d=12:r=48000".into(),
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-crf".into(),
            "20".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-c:a".into(),
            "aac".into(),
        ]
    };
    let mk = |n: &str, size: &str, rate: u32| make(n, &video(size, rate).iter().map(String::as_str).collect::<Vec<_>>());
    let (hd, uhd) = (mk("hd.mp4", "1920x1080", 30)?, mk("uhd.mp4", "3840x2160", 30)?);
    let clip = |id: &str, m: &Media, start: i64, d: i64| Clip {
        id: id.into(),
        media: Some(m.id.clone()),
        start,
        duration: d,
        ..Default::default()
    };
    let track = |id: &str, kind: TrackKind, clips: Vec<Clip>| Track { id: id.into(), kind, clips, ..Default::default() };
    let project = |w, h, media: &[&Media], tracks: Vec<Track>| Project {
        format: FORMAT.into(),
        version: VERSION,
        id: "bench".into(),
        name: "Benchmark".into(),
        settings: bakuedit_engine::model::Settings { width: w, height: h, fps: Rate::new(30, 1), ..Default::default() },
        media: media.iter().map(|m| (*m).clone()).collect(),
        sequences: vec![Sequence { id: "main".into(), tracks, ..Default::default() }],
        root: "main".into(),
        ..Default::default()
    };
    let one = project(1920, 1080, &[&hd], vec![track("v", TrackKind::Video, vec![clip("a", &hd, 0, 10 * SEC)])]);
    let four = project(3840, 2160, &[&uhd], vec![track("v", TrackKind::Video, vec![clip("a", &uhd, 0, 10 * SEC)])]);
    // Two pictures, a transition, a grade, a blur and an animated title
    let busy = {
        let mut a = clip("a", &hd, 0, 5 * SEC);
        a.grade = Some(Grade { filter: Some("cinematicWarm".into()), ..Default::default() });
        let mut b = Clip { source_in: SEC, ..clip("b", &hd, 5 * SEC, 5 * SEC) };
        b.transition_in = Some(Transition { kind: "crossDissolve".into(), duration: SEC, ..Default::default() });
        let mut c = clip("c", &hd, 0, 10 * SEC);
        c.transform.scale = 0.3;
        c.transform.x = 0.3;
        c.audio.muted = true;
        c.effects = vec![Effect { id: "e".into(), kind: "gaussianBlur".into(), ..Default::default() }];
        let title = Clip {
            id: "t".into(),
            kind: ClipKind::Text,
            duration: 10 * SEC,
            text: Some(Text { content: "Benchmark title".into(), reveal: Some(Reveal::default()), ..Default::default() }),
            ..Default::default()
        };
        project(
            1920,
            1080,
            &[&hd],
            vec![
                track("v", TrackKind::Video, vec![a, b]),
                track("o", TrackKind::Overlay, vec![c]),
                track("t", TrackKind::Text, vec![title]),
            ],
        )
    };
    let store = Arc::new(Store::new(t.dir.path().join("sound")));
    let mut export = |name: &str, p: &Project, hardware: bool| -> R<()> {
        eprintln!("{name} …");
        let s = export::Settings {
            path: t.dir.path().join("out.mp4").to_string_lossy().into(),
            width: p.settings.width,
            height: p.settings.height,
            fps: p.settings.fps,
            hardware,
            ..Default::default()
        };
        let r = run_export(p, s, &store, true)?;
        rows.push((format!("{name} ({})", r.encoder), r.frames as f64 / r.seconds, "frames/s"));
        Ok(())
    };
    export("Export 1080p, one clip", &one, false)?;
    export("Export 1080p, one clip", &one, true)?;
    export("Export 1080p, two layers with effects and a title", &busy, true)?;
    export("Export 4K, one clip", &four, true)?;

    eprintln!("Preview …");
    let mut preview = |name: &str, p: &Project, w: u32, h: u32| -> R<()> {
        let mut r = Renderer::new(512 << 20, false)?;
        let f = |n: i64| p.settings.fps.frame_to_ticks(n);
        for n in 0..5 {
            r.pixels(p, "main", f(n), w, h, &Options::default())?;
        }
        let t = Instant::now();
        for n in 5..205 {
            r.pixels(p, "main", f(n), w, h, &Options::default())?;
        }
        rows.push((format!("{name}, forward"), t.elapsed().as_secs_f64() * 5.0, "ms per frame"));
        // With an empty cache, so that every jump has to find and decode its frame
        let mut r = Renderer::new(512 << 20, false)?;
        r.pixels(p, "main", 0, w, h, &Options::default())?;
        let mut l: Vec<f64> = (0..20)
            .map(|k| {
                let t = Instant::now();
                r.pixels(p, "main", f((k * 7919) % 299), w, h, &Options::default()).map(|_| t.elapsed().as_secs_f64() * 1000.0)
            })
            .collect::<Result<_, _>>()?;
        l.sort_by(f64::total_cmp);
        rows.push((format!("{name}, jump (median)"), l[10], "ms"));
        Ok(())
    };
    preview("Preview 540p of 1080p media", &one, 960, 540)?;
    preview("Preview 540p with effects", &busy, 960, 540)?;
    preview("Preview 540p of 4K media", &four, 960, 540)?;

    eprintln!("Large project …");
    let n = 2000;
    let big = project(
        1920,
        1080,
        &[&hd],
        (0..8)
            .map(|k| {
                track(
                    &format!("t{k}"),
                    TrackKind::Video,
                    (0..n / 8).map(|i| clip(&format!("{k}-{i}"), &hd, i * 2 * SEC, 2 * SEC)).collect(),
                )
            })
            .collect(),
    );
    let text = serde_json::to_string(&big)?;
    let t0 = Instant::now();
    let p = Project::parse(&text)?;
    rows.push((format!("Open a project with {n} clips ({:.1} MB)", text.len() as f64 / 1e6), t0.elapsed().as_secs_f64() * 1000.0, "ms"));
    let mut r = Renderer::new(512 << 20, false)?;
    r.pixels(&p, "main", 40 * SEC, 960, 540, &Options::default())?;
    let t0 = Instant::now();
    for i in 0..30 {
        r.pixels(&p, "main", 40 * SEC + p.settings.fps.frame_to_ticks(i), 960, 540, &Options::default())?;
    }
    rows.push((format!("Preview 540p, 8 stacked videos among {n} clips"), t0.elapsed().as_secs_f64() * 1000.0 / 30.0, "ms per frame"));

    let g = Gpu::get()?;
    println!("Graphics: {} ({}){}", g.name, g.backend, if g.software { ", software" } else { "" });
    println!(
        "FFmpeg {}, {} processors, {} {}\n",
        ffmpeg::tools().version,
        std::thread::available_parallelism()?,
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    println!("| Measurement | Result |\n| --- | --- |");
    for (n, v, u) in &rows {
        println!("| {n} | {v:.1} {u} |");
    }
    if let Some(f) = out {
        std::fs::write(
            f,
            serde_json::to_string_pretty(
                &json!({ "graphics": g.name, "results": rows.iter().map(|(n, v, u)| json!({ "name": n, "value": v, "unit": u })).collect::<Vec<_>>() }),
            )?,
        )?;
    }
    Ok(())
}
