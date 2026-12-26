//! Writes a sequence to a file. Pictures come from the same renderer as the preview, sound from the same mixer.

use crate::{
    audio::{
        RATE, Sample, analyze,
        mixer::{Mixer, sounding},
        store::Store,
    },
    captions,
    error::{Error, Result, invalid},
    ffmpeg::{self, Capabilities, Guard, Messages},
    jobs::Handle,
    model::*,
    scene::{Options, Renderer},
    time::{Rate, Ticks, seconds, to_samples},
};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, mpsc::sync_channel},
    time::Instant,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// File, or folder for a picture sequence
    pub path: String,
    /// mp4, mov, webm, mkv, gif, png, wav, mp3, m4a, flac, ogg
    pub format: String,
    /// h264, hevc, av1, vp9, prores
    pub video: String,
    /// aac, opus, pcm, flac, mp3, none
    pub audio: String,
    pub width: u32,
    pub height: u32,
    pub fps: Rate,
    /// 1 to 100. Used when there is no bitrate.
    pub quality: u32,
    /// kbit/s, 0 for constant quality
    pub bitrate: u32,
    pub audio_bitrate: u32,
    pub hardware: bool,
    pub transparent: bool,
    pub start: Option<Ticks>,
    pub end: Option<Ticks>,
    /// burn, embed, sidecar, none
    pub captions: String,
    /// Target in LUFS
    pub loudness: Option<f64>,
    pub attribution: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            path: String::new(),
            format: "mp4".into(),
            video: "h264".into(),
            audio: "aac".into(),
            width: 1920,
            height: 1080,
            fps: Rate::default(),
            quality: 70,
            bitrate: 0,
            audio_bitrate: 192,
            hardware: false,
            transparent: false,
            start: None,
            end: None,
            captions: "burn".into(),
            loudness: None,
            attribution: false,
        }
    }
}

const AUDIO_ONLY: [&str; 5] = ["wav", "mp3", "m4a", "flac", "ogg"];

impl Settings {
    pub fn has_video(&self) -> bool {
        !AUDIO_ONLY.contains(&self.format.as_str())
    }
    fn has_audio(&self) -> bool {
        !matches!(self.format.as_str(), "gif" | "png") && self.audio != "none"
    }

    fn check(&self) -> Result<()> {
        if self.path.is_empty() {
            return invalid("Choose where to save the export.");
        }
        if self.has_video() {
            if !(16..=8192).contains(&self.width) || !(16..=8192).contains(&self.height) {
                return invalid("The export must measure between 16 and 8192 pixels on each side.");
            }
            if !self.fps.is_valid() || self.fps.as_f64() > 240.0 {
                return invalid("The frame rate of the export must be between 1 and 240.");
            }
        }
        let ok = match self.format.as_str() {
            "mp4" => {
                matches!(self.video.as_str(), "h264" | "hevc" | "av1") && matches!(self.audio.as_str(), "aac" | "mp3" | "opus" | "none")
            }
            "mov" => matches!(self.video.as_str(), "h264" | "hevc" | "prores") && matches!(self.audio.as_str(), "aac" | "pcm" | "none"),
            "webm" => matches!(self.video.as_str(), "vp9" | "av1") && matches!(self.audio.as_str(), "opus" | "none"),
            "mkv" => matches!(self.video.as_str(), "h264" | "hevc" | "av1" | "vp9" | "prores"),
            "gif" | "png" | "wav" | "mp3" | "m4a" | "flac" | "ogg" => true,
            _ => false,
        };
        if !ok {
            return invalid(format!("{} files cannot hold {} with {}.", self.format.to_uppercase(), self.video, self.audio));
        }
        if self.transparent
            && self.has_video()
            && !(self.format == "png" || self.video == "prores" || (self.video == "vp9" && self.format == "webm"))
        {
            return invalid("Transparency needs ProRes in MOV, VP9 in WebM, or a PNG sequence.");
        }
        Ok(())
    }
}

/// The part of the export that the project fills. Another shape gets bars instead of a stretched picture.
fn inner(p: &Project, s: &Settings) -> (u32, u32) {
    let (pw, ph) = (p.settings.width as f64, p.settings.height as f64);
    let k = (s.width as f64 / pw).min(s.height as f64 / ph);
    let side = |full: u32, own: f64| if (own * k - full as f64).abs() < 2.5 { full } else { ((own * k / 2.0).round() as u32 * 2).max(2) };
    (side(s.width, pw), side(s.height, ph))
}

/// Encoder name and its arguments
fn video_encoder(s: &Settings, caps: &Capabilities, log: &mut Vec<String>) -> Result<(String, Vec<String>)> {
    let q = s.quality.clamp(1, 100) as f64 / 100.0;
    let rate = |a: &mut Vec<String>| {
        if s.bitrate > 0 {
            a.extend([
                "-b:v".into(),
                format!("{}k", s.bitrate),
                "-maxrate".into(),
                format!("{}k", s.bitrate * 3 / 2),
                "-bufsize".into(),
                format!("{}k", s.bitrate * 2),
            ]);
            true
        } else {
            false
        }
    };
    let crf = |worst: f64, best: f64| format!("{:.0}", worst + (best - worst) * q);
    let mut a: Vec<String> = vec![];
    if s.hardware && matches!(s.video.as_str(), "h264" | "hevc" | "av1") {
        // In the order of preference
        for kind in ["videotoolbox", "nvenc", "qsv", "amf", "vaapi"] {
            let name = format!("{}_{kind}", s.video);
            if !caps.hardware.contains(&name) {
                continue;
            }
            if !rate(&mut a) {
                match kind {
                    "videotoolbox" if cfg!(target_arch = "aarch64") => a.extend(["-q:v".into(), crf(30.0, 85.0)]),
                    "nvenc" => a.extend(["-rc".into(), "vbr".into(), "-cq".into(), crf(38.0, 16.0), "-b:v".into(), "0".into()]),
                    "qsv" => a.extend(["-global_quality".into(), crf(38.0, 16.0)]),
                    "amf" => a.extend(["-rc".into(), "cqp".into(), "-qp_i".into(), crf(38.0, 16.0), "-qp_p".into(), crf(38.0, 16.0)]),
                    "vaapi" => a.extend(["-qp".into(), crf(38.0, 16.0)]),
                    _ => {
                        let k = s.width as f64 * s.height as f64 * s.fps.as_f64() * (0.03 + 0.17 * q * q) / 1000.0;
                        a.extend(["-b:v".into(), format!("{k:.0}k")]);
                    }
                }
            }
            if s.video == "hevc" && kind != "vaapi" {
                a.extend(["-tag:v".into(), "hvc1".into()]);
            }
            return Ok((name, a));
        }
        log.push(format!("No hardware encoder for {} works on this computer. Using software.", s.video));
    }
    let names: &[&str] = match s.video.as_str() {
        "h264" => &["libx264", "libopenh264", "h264_videotoolbox", "h264_mf"],
        "hevc" => &["libx265", "hevc_videotoolbox", "hevc_mf"],
        "av1" => &["libsvtav1", "libaom-av1", "librav1e"],
        "vp9" => &["libvpx-vp9"],
        "prores" => &["prores_ks"],
        x => return invalid(format!("The codec {x} is not known.")),
    };
    let Some(name) = names.iter().find(|n| caps.encoders.contains(**n)) else {
        return Err(Error::Unavailable(format!(
            "This FFmpeg cannot write {}. Install a build with {}, or choose another codec.",
            s.video, names[0]
        )));
    };
    if *name != names[0] {
        log.push(format!("{} is not part of this FFmpeg. Using {name}.", names[0]));
    }
    match *name {
        "prores_ks" => a.extend([
            "-profile:v".into(),
            if s.transparent {
                "4444"
            } else if q > 0.75 {
                "hq"
            } else {
                "standard"
            }
            .into(),
            "-vendor".into(),
            "apl0".into(),
        ]),
        "libx264" | "libx265" => {
            a.extend(["-preset".into(), "medium".into()]);
            if !rate(&mut a) {
                a.extend(["-crf".into(), if *name == "libx264" { crf(36.0, 13.0) } else { crf(38.0, 16.0) }]);
            }
            if *name == "libx265" {
                a.extend(["-tag:v".into(), "hvc1".into(), "-x265-params".into(), "log-level=error".into()]);
            }
        }
        "libsvtav1" => {
            a.extend(["-preset".into(), "8".into()]);
            if s.bitrate > 0 { a.extend(["-b:v".into(), format!("{}k", s.bitrate)]) } else { a.extend(["-crf".into(), crf(55.0, 18.0)]) }
        }
        "libaom-av1" | "libvpx-vp9" => {
            a.extend(["-cpu-used".into(), "5".into(), "-row-mt".into(), "1".into()]);
            if !rate(&mut a) {
                a.extend(["-b:v".into(), "0".into(), "-crf".into(), crf(52.0, 16.0)]);
            }
        }
        _ => {
            if !rate(&mut a) {
                let k = s.width as f64 * s.height as f64 * s.fps.as_f64() * (0.03 + 0.17 * q * q) / 1000.0;
                a.extend(["-b:v".into(), format!("{k:.0}k")]);
            }
        }
    }
    Ok((name.to_string(), a))
}

fn audio_encoder(s: &Settings, caps: &Capabilities) -> Result<Vec<String>> {
    let codec = match s.format.as_str() {
        "wav" => "pcm",
        "mp3" => "mp3",
        "m4a" => "aac",
        "flac" => "flac",
        "ogg" => "opus",
        _ => s.audio.as_str(),
    };
    let (names, lossy): (&[&str], bool) = match codec {
        "aac" => (&["aac"], true),
        "opus" => (&["libopus"], true),
        "mp3" => (&["libmp3lame", "libshine"], true),
        "flac" => (&["flac"], false),
        "pcm" => (&["pcm_s24le"], false),
        x => return invalid(format!("The sound format {x} is not known.")),
    };
    let Some(n) = names.iter().find(|n| caps.encoders.contains(**n)) else {
        return Err(Error::Unavailable(format!("This FFmpeg cannot write {codec} sound.")));
    };
    let mut a = vec!["-c:a".to_string(), n.to_string()];
    if lossy {
        a.extend(["-b:a".into(), format!("{}k", s.audio_bitrate.clamp(32, 510))]);
    }
    Ok(a)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub path: String,
    pub size: u64,
    pub frames: i64,
    pub duration: f64,
    pub seconds: f64,
    pub fps: f64,
    pub encoder: String,
    pub extra: Vec<String>,
}

/// Mixes the whole range into a file of raw samples.
pub fn mixdown(p: &Project, sequence: &str, store: &Arc<Store>, from: Ticks, to: Ticks, out: &Path, h: &Handle, share: f64) -> Result<f32> {
    let clips = sounding(p, sequence);
    let n = clips.len().max(1) as f64;
    for (i, (c, m)) in clips.iter().enumerate() {
        store.prepare(c, m, &h.cancel, &mut |x| {
            h.progress(share * 0.6 * (i as f64 + x) / n, format!("Preparing the sound of {}", m.name))
        })?;
    }
    let mut mixer = Mixer::new(store.clone());
    let (a, b) = (to_samples(from, RATE), to_samples(to, RATE));
    mixer.seek(a);
    let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(out)?);
    let mut at = a;
    let mut top = 0f32;
    while at < b {
        h.cancel.check()?;
        let n = ((b - at) as usize).min(RATE as usize / 2);
        let s = mixer.read(p, sequence, n)?;
        if let Some(c) = mixer.missing.first() {
            return Err(Error::Audio(format!("The sound of clip {c} was not ready.")));
        }
        top = s.iter().fold(top, |m, x| m.max(x[0].abs()).max(x[1].abs()));
        f.write_all(bytemuck::cast_slice::<Sample, u8>(&s))?;
        at += n as i64;
        h.progress(share * (0.6 + 0.4 * (at - a) as f64 / (b - a) as f64), "Mixing sound");
    }
    f.flush()?;
    Ok(top)
}

pub fn run(p: &Project, sequence: &str, s: &Settings, store: &Arc<Store>, memory_mb: usize, h: &Handle) -> Result<Report> {
    let began = Instant::now();
    s.check()?;
    let mut p = p.clone();
    p.validate()?;
    let q = p.sequence(sequence).ok_or_else(|| Error::NotFound("The sequence".into()))?;
    let end = q.duration();
    let (from, to) = (s.start.unwrap_or(0).max(0), s.end.unwrap_or(end).min(end));
    if to <= from {
        return invalid("There is nothing to export in this range.");
    }
    let missing: Vec<&str> = p
        .media
        .iter()
        .filter(|m| m.placeholder.is_none() && !Path::new(&m.path).is_file() && used(&p, &m.id))
        .map(|m| m.name.as_str())
        .collect();
    if !missing.is_empty() {
        return invalid(format!("These files are missing: {}. Relink them before the export.", missing.join(", ")));
    }
    let cues = captions::from_sequence(q, from, to);
    let burn = s.captions == "burn";
    if !burn {
        for q in &mut p.sequences {
            q.tracks.iter_mut().filter(|t| t.kind == TrackKind::Caption).for_each(|t| t.hidden = true);
        }
    }
    let caps = ffmpeg::capabilities()?;
    let target = PathBuf::from(&s.path);
    let folder = if s.format == "png" { target.clone() } else { target.parent().map(Path::to_path_buf).unwrap_or_default() };
    if s.format == "png" {
        std::fs::create_dir_all(&folder)?;
        if std::fs::read_dir(&folder)?.next().is_some() {
            return invalid("Choose an empty folder for the pictures.");
        }
    }
    if !folder.as_os_str().is_empty() && !folder.is_dir() {
        return Err(Error::NotFound(format!("The folder {}", folder.display())));
    }
    if p.media.iter().any(|m| Path::new(&m.path) == target) {
        return invalid("This would overwrite a file that the project uses. Choose another name.");
    }
    let work = tempfile::Builder::new().prefix("bakuedit-export-").tempdir()?;
    let frames = s.fps.frames_in(to - from).max(1);
    let length = s.fps.frame_to_ticks(frames);
    let with_sound = s.has_audio() && (!sounding(&p, sequence).is_empty() || !s.has_video());
    let share = if s.has_video() { 0.08 } else { 0.8 };
    let mut gain = None;
    let mix = work.path().join("mix.f32");
    if with_sound {
        let until = if s.has_video() { from + length } else { to };
        let top = mixdown(&p, sequence, store, from, until, &mix, h, share)?;
        h.log(format!("Mixed the sound. Peak {:.1} dBFS.", 20.0 * (top.max(1e-6) as f64).log10()));
        if let Some(t) = s.loudness.filter(|_| top > 1e-4) {
            // `loudness` reads raw samples by their extension.
            let raw = work.path().join("mix.pcm");
            std::fs::rename(&mix, &raw)?;
            let l = analyze::loudness(&raw, 0.0, seconds(until - from), &h.cancel);
            std::fs::rename(&raw, &mix)?;
            let l = l?;
            let g = (t - l.integrated).clamp(-30.0, 30.0);
            h.log(format!("Loudness {:.1} LUFS, changed by {g:+.1} dB to {t:.0} LUFS.", l.integrated));
            gain = Some(g);
        }
    }

    let mut log = vec![];
    let mut c = ffmpeg::base()?;
    let mut encoder = String::from("sound only");
    let (iw, ih) = inner(&p, s);
    if s.has_video() {
        c.args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{iw}x{ih}"),
            "-framerate",
            &format!("{}/{}", s.fps.num, s.fps.den),
            "-i",
            "pipe:0",
        ]);
    }
    if with_sound {
        c.args(["-f", "f32le", "-ar", "48000", "-ac", "2", "-i"]).arg(ffmpeg::url(&mix));
    }
    let sub = work.path().join("captions.srt");
    let embed = s.captions == "embed" && !cues.is_empty() && matches!(s.format.as_str(), "mp4" | "mov" | "mkv" | "webm");
    if embed {
        std::fs::write(&sub, captions::to_srt(&cues))?;
        c.arg("-i").arg(ffmpeg::url(&sub));
    }
    let sound_index = usize::from(s.has_video());
    if s.has_video() {
        let pad = if (iw, ih) == (s.width, s.height) {
            String::new()
        } else {
            let b = crate::model::color(&p.settings.background).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            log.push(format!("The project has another shape. It is drawn at {iw}×{ih} with bars around it."));
            format!(
                "pad={}:{}:(ow-iw)/2:(oh-ih)/2:color=0x{:02x}{:02x}{:02x}@{},",
                s.width,
                s.height,
                b[0],
                b[1],
                b[2],
                if s.transparent { 0 } else { 1 }
            )
        };
        let color = "scale=out_color_matrix=bt709:out_range=tv:flags=bicubic+accurate_rnd+full_chroma_int";
        match s.format.as_str() {
            "gif" => {
                encoder = "gif".into();
                c.args([
                    "-filter_complex",
                    &format!("[0:v]{pad}split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a"),
                    "-loop",
                    "0",
                ]);
            }
            "png" => {
                encoder = "png".into();
                c.args(["-map", "0:v", "-vf", &format!("{pad}format={}", if s.transparent { "rgba" } else { "rgb24" })]);
            }
            _ => {
                let (name, args) = video_encoder(s, &caps, &mut log)?;
                if (s.width % 2 != 0 || s.height % 2 != 0) && name != "prores_ks" {
                    return invalid("This codec needs an even width and height.");
                }
                let format = match (name.as_str(), s.transparent) {
                    ("prores_ks", true) => "yuva444p10le",
                    ("prores_ks", false) => "yuv422p10le",
                    ("libvpx-vp9", true) => "yuva420p",
                    (n, _) if n.ends_with("_vaapi") => "nv12",
                    _ => "yuv420p",
                };
                let mut f = format!("{pad}{color},format={format}");
                if name.ends_with("_vaapi") {
                    c.args(["-vaapi_device", "/dev/dri/renderD128"]);
                    f.push_str(",hwupload");
                }
                c.args(["-map", "0:v", "-vf", &f, "-c:v", &name]).args(&args);
                if name == "libvpx-vp9" && s.transparent {
                    c.args(["-auto-alt-ref", "0", "-metadata:s:v:0", "alpha_mode=1"]);
                }
                c.args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"]);
                encoder = name;
            }
        }
    }
    if with_sound {
        c.args(["-map", &format!("{sound_index}:a")]);
        if let Some(g) = gain {
            c.args(["-af", &format!("volume={g:.3}dB,alimiter=limit=0.891:attack=5:release=80:level=0")]);
        }
        c.args(audio_encoder(s, &caps)?);
    }
    if embed {
        let i = sound_index + usize::from(with_sound);
        c.args([
            "-map",
            &format!("{i}:s"),
            "-c:s",
            match s.format.as_str() {
                "mp4" | "mov" => "mov_text",
                "webm" => "webvtt",
                _ => "srt",
            },
        ]);
    }
    if matches!(s.format.as_str(), "mp4" | "mov" | "m4a") {
        c.args(["-movflags", "+faststart"]);
    }
    c.args(["-metadata", &format!("title={}", p.name), "-metadata", "comment=Made with BakuEdit"]);
    // Written beside the target and renamed at the end, so that a failed export never looks like a finished one.
    let part = if s.format == "png" {
        folder.join("frame_%06d.png")
    } else {
        folder.join(format!(".bakuedit-{}.part.{}", uuid::Uuid::new_v4().simple(), s.format))
    };
    c.arg("-y").arg(ffmpeg::url(&part));
    for l in log {
        h.log(l);
    }
    h.log(format!("Encoder: {encoder}, {frames} frames at {}×{}", s.width, s.height));
    let r = if s.has_video() {
        pictures(&p, sequence, s, from, frames, c, memory_mb, h, share)
    } else {
        ffmpeg::run(c, &h.cancel, |x| h.progress(share + (1.0 - share) * x / seconds(to - from), "Writing sound")).map(drop)
    };
    if let Err(e) = r {
        if s.format == "png" {
            for f in std::fs::read_dir(&folder)?.flatten().filter(|f| f.file_name().to_string_lossy().starts_with("frame_")) {
                drop(std::fs::remove_file(f.path()));
            }
        } else {
            drop(std::fs::remove_file(&part));
        }
        return Err(e);
    }
    let mut size = 0;
    if s.format == "png" {
        for f in std::fs::read_dir(&folder)?.flatten() {
            size += f.metadata()?.len();
        }
    } else {
        let checked = crate::media::probe::probe(&part);
        match checked {
            Ok(m) => h.log(format!(
                "Checked the file: {:.3} s, {}×{}, {} {}",
                seconds(m.duration),
                m.width,
                m.height,
                m.video_codec,
                m.audio_codec
            )),
            Err(e) => {
                drop(std::fs::remove_file(&part));
                return Err(Error::Ffmpeg(format!("The finished file could not be read back: {e}")));
            }
        }
        if target.exists() {
            std::fs::remove_file(&target)?;
        }
        std::fs::rename(&part, &target)?;
        size = std::fs::metadata(&target)?.len();
    }
    let mut extra = vec![];
    let beside = |e: &str| if s.format == "png" { folder.join(format!("project.{e}")) } else { target.with_extension(e) };
    if s.captions == "sidecar" && !cues.is_empty() {
        for (e, text) in [("srt", captions::to_srt(&cues)), ("vtt", captions::to_vtt(&cues))] {
            std::fs::write(beside(e), text)?;
            extra.push(beside(e).to_string_lossy().into_owned());
        }
    }
    if s.attribution {
        let f = beside("credits.txt");
        std::fs::write(&f, crate::library::attribution(&p))?;
        extra.push(f.to_string_lossy().into_owned());
    }
    let took = began.elapsed().as_secs_f64();
    h.log(format!("Finished in {took:.1} s."));
    Ok(Report {
        path: s.path.clone(),
        size,
        frames: if s.has_video() { frames } else { 0 },
        duration: seconds(if s.has_video() { length } else { to - from }),
        seconds: took,
        fps: frames as f64 / took,
        encoder,
        extra,
    })
}

/// Whether a clip that can be seen or heard uses this media
fn used(p: &Project, media: &str) -> bool {
    p.sequences.iter().flat_map(|q| &q.tracks).flat_map(|t| &t.clips).any(|c| !c.disabled && c.media.as_deref() == Some(media))
}

#[allow(clippy::too_many_arguments)]
fn pictures(
    p: &Project,
    sequence: &str,
    s: &Settings,
    from: Ticks,
    frames: i64,
    mut c: std::process::Command,
    memory_mb: usize,
    h: &Handle,
    share: f64,
) -> Result<()> {
    let mut r = Renderer::new(memory_mb << 20, false)?;
    h.log(format!("Graphics: {} ({}){}", r.gpu.name, r.gpu.backend, if r.gpu.software { ", software rendering" } else { "" }));
    c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let (w, height) = inner(p, s);
    let mut child = Guard(c.spawn()?);
    let mut messages = Messages::collect(&mut child.0);
    let mut stdin = child.0.stdin.take().expect("piped");
    let (tx, rx) = sync_channel::<Vec<u8>>(2);
    let (back, spare) = sync_channel::<Vec<u8>>(4);
    let writer = std::thread::spawn(move || {
        for b in rx {
            if stdin.write_all(&b).is_err() {
                return false;
            }
            drop(back.try_send(b));
        }
        true
    });
    let o = Options { strict: true, transparent: s.transparent, ..Default::default() };
    let mut waiting = std::collections::VecDeque::new();
    let mut sent = 0;
    let began = Instant::now();
    let mut send = |b: crate::gpu::Readback| -> Result<bool> {
        let mut v = spare.try_recv().unwrap_or_default();
        v.clear();
        b.read_into(&mut v)?;
        if tx.send(v).is_err() {
            return Ok(false);
        }
        sent += 1;
        if sent % 5 == 0 || sent == frames {
            let fps = sent as f64 / began.elapsed().as_secs_f64().max(0.001);
            h.progress(share + (0.99 - share) * sent as f64 / frames as f64, format!("Frame {sent} of {frames}, {fps:.0} per second"));
        }
        Ok(true)
    };
    let mut alive = true;
    let mut result = Ok(());
    for n in 0..frames {
        if h.cancel.is_cancelled() {
            result = Err(Error::Cancelled);
            break;
        }
        let t = from + s.fps.frame_to_ticks(n);
        match r.frame(p, sequence, t, w, height, &o) {
            Ok((enc, tex)) => waiting.push_back(r.gpu.submit(enc, &tex, s.transparent)),
            Err(e) => {
                result = Err(e);
                break;
            }
        }
        // Three pictures in flight keep the graphics card busy.
        if waiting.len() >= 3 {
            match send(waiting.pop_front().expect("not empty")) {
                Ok(a) => alive = a,
                Err(e) => result = Err(e),
            }
            if !alive || result.is_err() {
                break;
            }
        }
    }
    while alive && result.is_ok() {
        let Some(b) = waiting.pop_front() else { break };
        match send(b) {
            Ok(a) => alive = a,
            Err(e) => result = Err(e),
        }
    }
    drop(tx);
    if let Err(e) = result {
        drop(child.0.kill());
        drop(writer.join());
        return Err(e);
    }
    drop(writer.join());
    let ok = child.0.wait()?.success();
    let m = messages.text();
    if !ok || !alive {
        return Err(Error::Ffmpeg(ffmpeg::explain(&m)));
    }
    if !m.is_empty() {
        h.log(m);
    }
    Ok(())
}
