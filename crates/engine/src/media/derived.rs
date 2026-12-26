//! Files made from imported media: thumbnails, timeline strips, waveforms and proxies. All of them live in the cache.

use crate::{
    audio::{analyze, store::Store},
    error::{Error, Result},
    ffmpeg,
    jobs::Cancel,
    model::{Media, MediaKind},
    time::seconds,
};
use std::path::{Path, PathBuf};

fn cached(path: PathBuf, make: impl FnOnce(&Path) -> Result<()>) -> Result<PathBuf> {
    if path.is_file() {
        return Ok(path);
    }
    std::fs::create_dir_all(path.parent().expect("in the cache"))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("tmp").to_string();
    let tmp = path.with_extension(format!("{}.part.{ext}", uuid::Uuid::new_v4().simple()));
    let r = make(&tmp).and_then(|_| Ok(std::fs::rename(&tmp, &path)?));
    if r.is_err() {
        drop(std::fs::remove_file(&tmp));
    }
    r.map(|_| path)
}

/// A JPEG or PNG of at most 320 pixels
pub fn thumbnail(cache: &Path, m: &Media) -> Result<PathBuf> {
    if m.kind == MediaKind::Svg {
        return cached(cache.join("thumbs").join(format!("{}.png", m.fingerprint)), |tmp| {
            let k = 320.0 / m.width.max(m.height).max(1) as f32;
            let (w, h) = (((m.width as f32 * k) as u32).max(1), ((m.height as f32 * k) as u32).max(1));
            let f = crate::shape::render_svg(Path::new(&m.path), w, h)?;
            save_png(tmp, f.w, f.h, &f.data)
        });
    }
    if !m.has_video {
        return Err(Error::NotFound("A picture in this file".into()));
    }
    let ext = if m.has_alpha { "png" } else { "jpg" };
    cached(cache.join("thumbs").join(format!("{}.{ext}", m.fingerprint)), |tmp| {
        let mut c = ffmpeg::base()?;
        let at = seconds(m.duration) * 0.1;
        if m.kind == MediaKind::Video && at > 0.05 {
            c.args(["-ss", &format!("{at:.3}")]);
        }
        let hdr = super::hdr::filter(m, &mut c)?;
        ffmpeg::guard(&mut c).arg("-i").arg(ffmpeg::url(Path::new(&m.path)));
        c.args([
            "-map",
            "0:V:0",
            "-frames:v",
            "1",
            "-vf",
            &format!("scale=320:320:force_original_aspect_ratio=decrease:force_divisible_by=2{hdr}"),
            "-update",
            "1",
            "-y",
        ])
        .arg(ffmpeg::url(tmp));
        ffmpeg::output(c, 1 << 20)?;
        if tmp.is_file() { Ok(()) } else { Err(Error::Ffmpeg("The file has no picture at this position.".into())) }
    })
}

/// Premultiplied pixels to a PNG file
pub fn save_png(path: &Path, w: u32, h: u32, data: &[u8]) -> Result<()> {
    let p = tiny_skia::PixmapRef::from_bytes(data, w, h).ok_or_else(|| Error::Invalid("The picture has no size.".into()))?;
    Ok(std::fs::write(path, p.encode_png().map_err(|e| Error::Invalid(e.to_string()))?)?)
}

pub const STRIP_HEIGHT: u32 = 54;
/// Pictures in a timeline strip, and the seconds between them
pub fn strip_plan(m: &Media) -> (u32, f64) {
    let d = seconds(m.duration).max(0.04);
    let n = (d.ceil() as u32).clamp(1, 150);
    (n, d / n as f64)
}
/// One JPEG with evenly spaced pictures side by side
pub fn strip(cache: &Path, m: &Media, cancel: &Cancel) -> Result<PathBuf> {
    let (n, every) = strip_plan(m);
    cached(cache.join("strips").join(format!("{}.jpg", m.fingerprint)), |tmp| {
        let mut c = ffmpeg::base()?;
        // Long files decode only key frames, which is exact enough for a small picture.
        if every > 2.0 {
            c.args(["-skip_frame", "nokey"]);
        }
        let hdr = super::hdr::filter(m, &mut c)?;
        ffmpeg::guard(&mut c)
            .arg("-i")
            .arg(ffmpeg::url(Path::new(m.proxy.as_deref().filter(|p| Path::new(p).is_file()).unwrap_or(&m.path))));
        let w = (STRIP_HEIGHT as f64 * m.width as f64 / m.height.max(1) as f64 / 2.0).round().clamp(8.0, 80.0) as u32 * 2;
        c.args([
            "-map",
            "0:V:0",
            "-an",
            "-vf",
            &format!("fps=1/{every:.6}:start_time=0:round=down,scale={w}:{STRIP_HEIGHT}{hdr},tile={n}x1"),
            "-frames:v",
            "1",
            "-update",
            "1",
            "-q:v",
            "5",
            "-y",
        ])
        .arg(ffmpeg::url(tmp));
        ffmpeg::run(c, cancel, |_| {}).map(drop)
    })
}

/// Pairs of lowest and highest values, 100 per second. See [`analyze::waveform`].
pub fn waveform(cache: &Path, store: &Store, m: &Media, cancel: &Cancel, progress: &mut (dyn FnMut(f64) + Send)) -> Result<PathBuf> {
    cached(cache.join("waves").join(format!("{}.wave", m.fingerprint)), |tmp| {
        let pcm = store.base(m, cancel, progress)?;
        let w = analyze::waveform(&pcm, cancel)?;
        Ok(std::fs::write(tmp, bytemuck::cast_slice::<i8, u8>(&w))?)
    })
}

/// A small copy with only key frames, which seeks quickly
pub fn proxy(cache: &Path, m: &Media, height: u32, cancel: &Cancel, progress: impl FnMut(f64) + Send) -> Result<PathBuf> {
    if m.kind != MediaKind::Video {
        return Err(Error::Invalid("Only videos need a proxy.".into()));
    }
    if m.has_alpha {
        return Err(Error::Invalid("Videos with transparency are used without a proxy.".into()));
    }
    let h = height.clamp(180, 1080).min(m.height) / 2 * 2;
    cached(cache.join("proxies").join(format!("{}-{h}.mp4", m.fingerprint)), |tmp| {
        let caps = ffmpeg::capabilities()?;
        let mut c = ffmpeg::base()?;
        ffmpeg::guard(&mut c).arg("-i").arg(ffmpeg::url(Path::new(&m.path)));
        // The same frame numbers as the original, or cuts would move
        let f = format!("fps={}/{}:start_time=0,scale=-2:{h},format=yuv420p", m.fps.num, m.fps.den);
        c.args(["-map", "0:V:0", "-an", "-vf", &f]);
        if caps.encoders.contains("libx264") {
            c.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-g", "10", "-bf", "0"]);
        } else {
            c.args(["-c:v", "mpeg4", "-q:v", "4", "-g", "10"]);
        }
        c.args(["-movflags", "+faststart", "-y"]).arg(ffmpeg::url(tmp));
        let mut progress = progress;
        let total = seconds(m.duration).max(0.1);
        ffmpeg::run(c, cancel, move |s| progress(s / total)).map(drop)
    })
}
