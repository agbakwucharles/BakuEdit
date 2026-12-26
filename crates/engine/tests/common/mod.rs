//! Media with known content, and shorthand for building projects.
#![allow(dead_code, unused_imports)]

pub use bakuedit_engine::{
    audio::store::Store,
    defs, export, ffmpeg,
    jobs::{Cancel, Jobs, State},
    media::probe,
    model::*,
    scene::{Options, Renderer},
    time::{Rate, TICKS_PER_SECOND as SEC, Ticks},
};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, LazyLock},
};

pub static DIR: LazyLock<tempfile::TempDir> = LazyLock::new(|| tempfile::Builder::new().prefix("bakuedit-test-").tempdir().unwrap());

pub fn ff(args: &[&str]) {
    let o = ffmpeg::command(&ffmpeg::ffmpeg().unwrap()).args(["-y", "-v", "error"]).args(args).output().unwrap();
    assert!(o.status.success(), "ffmpeg {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

pub const CELLS: usize = 8;
/// A video whose every frame carries its own number as an 8 × 2 grid of black and white cells.
pub fn numbered(name: &str, w: u32, h: u32, fps: &str, frames: u32, codec: &[&str]) -> Media {
    let p = DIR.path().join(name);
    let size = format!("{w}x{h}");
    let mut c = ffmpeg::command(&ffmpeg::ffmpeg().unwrap());
    c.args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "gray", "-s", &size, "-r", fps, "-i", "-"])
        .args(codec)
        .arg(&p)
        .stdin(Stdio::piped());
    let mut child = c.spawn().unwrap();
    {
        let mut i = child.stdin.take().unwrap();
        for n in 0..frames {
            let mut b = vec![0u8; (w * h) as usize];
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let k = (y * 2 / h as usize) * CELLS + x * CELLS / w as usize;
                    b[y * w as usize + x] = if n >> k & 1 == 1 { 235 } else { 20 };
                }
            }
            i.write_all(&b).unwrap();
        }
    }
    assert!(child.wait().unwrap().success());
    media(&p)
}
pub const H264: [&str; 8] = ["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-g", "48"];

/// Reads the number back from RGBA pixels.
pub fn number(px: &[u8], w: u32, h: u32) -> u32 {
    let (w, h) = (w as usize, h as usize);
    (0..CELLS * 2).map(|k| ((px[((k / CELLS * 2 + 1) * h / 4 * w + ((k % CELLS) * 2 + 1) * w / (CELLS * 2)) * 4] > 127) as u32) << k).sum()
}

pub fn media(p: &Path) -> Media {
    let mut m = probe::probe(p).unwrap();
    m.id = p.file_stem().unwrap().to_string_lossy().into_owned();
    m
}
pub fn tone(name: &str, hz: f64, seconds: f64, amplitude: f64) -> Media {
    let p = DIR.path().join(name);
    ff(&[
        "-f",
        "lavfi",
        "-i",
        &format!("aevalsrc={amplitude}*sin(2*PI*{hz}*t)|{amplitude}*sin(2*PI*{hz}*t):s=48000:d={seconds}"),
        p.to_str().unwrap(),
    ]);
    media(&p)
}
/// A colorful picture
pub fn picture(name: &str, w: u32, h: u32, source: &str) -> Media {
    let p = DIR.path().join(name);
    ff(&[
        "-f",
        "lavfi",
        "-i",
        &format!("{source}{}s={w}x{h}", if source.contains('=') { ":" } else { "=" }),
        "-frames:v",
        "1",
        p.to_str().unwrap(),
    ]);
    media(&p)
}

pub fn clip(id: &str, m: &Media, start: Ticks, duration: Ticks) -> Clip {
    Clip { id: id.into(), name: id.into(), media: Some(m.id.clone()), start, duration, ..Default::default() }
}
pub fn title(id: &str, text: Text, start: Ticks, duration: Ticks) -> Clip {
    Clip { id: id.into(), name: id.into(), kind: ClipKind::Text, text: Some(text), start, duration, ..Default::default() }
}
pub fn solid(id: &str, color: &str, start: Ticks, duration: Ticks) -> Clip {
    Clip { id: id.into(), name: id.into(), kind: ClipKind::Solid, color: Some(color.into()), start, duration, ..Default::default() }
}
pub fn track(id: &str, kind: TrackKind, clips: Vec<Clip>) -> Track {
    Track { id: id.into(), name: id.into(), kind, clips, ..Default::default() }
}
pub fn project(w: u32, h: u32, fps: Rate, media: &[&Media], tracks: Vec<Track>) -> Project {
    let p = Project {
        format: FORMAT.into(),
        version: VERSION,
        id: "test".into(),
        name: "Test".into(),
        settings: Settings { width: w, height: h, fps, ..Default::default() },
        media: media.iter().map(|m| (*m).clone()).collect(),
        sequences: vec![Sequence { id: "main".into(), name: "Main".into(), tracks, ..Default::default() }],
        root: "main".into(),
        ..Default::default()
    };
    p.validate().unwrap();
    p
}
pub fn rate(n: u32, d: u32) -> Rate {
    Rate { num: n, den: d }
}

pub fn renderer() -> Renderer {
    Renderer::new(256 << 20, false).unwrap()
}
pub fn px(b: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    b[i..i + 4].try_into().unwrap()
}
pub fn near(a: [u8; 4], b: [u8; 4], tolerance: i32) -> bool {
    a.iter().zip(b).all(|(a, b)| (*a as i32 - b as i32).abs() <= tolerance)
}
/// Mean difference per channel
pub fn difference(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(a, b)| (*a as f64 - *b as f64).abs()).sum::<f64>() / a.len() as f64
}

pub struct Lab {
    pub jobs: Arc<Jobs>,
    pub store: Arc<Store>,
}
pub fn lab() -> Lab {
    Lab { jobs: Jobs::new(2), store: Arc::new(Store::new(DIR.path().join("sound"))) }
}
impl Lab {
    pub fn export(&self, p: &Project, s: export::Settings) -> std::result::Result<export::Report, String> {
        let (p, store) = (p.clone(), self.store.clone());
        let id = self.jobs.start("export", "test", move |h| Ok(serde_json::to_value(export::run(&p, &p.root, &s, &store, 256, h)?)?));
        let j = self.jobs.wait(id).unwrap();
        match j.state {
            State::Done => Ok(serde_json::from_value(j.result).unwrap()),
            s => Err(format!("{s:?}: {:?}", j.error)),
        }
    }
}
pub fn settings(name: &str, w: u32, h: u32, fps: Rate) -> export::Settings {
    export::Settings {
        path: DIR.path().join(name).to_string_lossy().into_owned(),
        width: w,
        height: h,
        fps,
        quality: 90,
        ..Default::default()
    }
}
/// All frames of a file as RGBA
pub fn decode(path: &str, w: u32, h: u32) -> Vec<Vec<u8>> {
    let o = ffmpeg::command(&ffmpeg::ffmpeg().unwrap())
        .args(["-v", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "rgba", "-fps_mode", "passthrough", "-"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    o.stdout.chunks_exact((w * h * 4) as usize).map(<[u8]>::to_vec).collect()
}
pub fn sound(path: &str) -> Vec<[f32; 2]> {
    let o = ffmpeg::command(&ffmpeg::ffmpeg().unwrap())
        .args(["-v", "error", "-i", path, "-f", "f32le", "-ac", "2", "-ar", "48000", "-"])
        .output()
        .unwrap();
    assert!(o.status.success());
    o.stdout
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| [f32::from_le_bytes(b[..4].try_into().unwrap()), f32::from_le_bytes(b[4..].try_into().unwrap())])
        .collect()
}
pub fn rms(b: &[[f32; 2]]) -> f64 {
    (b.iter().map(|s| (s[0] as f64).powi(2)).sum::<f64>() / b.len().max(1) as f64).sqrt()
}
