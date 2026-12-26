use crate::{
    error::{Error, Result, invalid},
    ffmpeg,
    model::{Media, MediaKind},
    time::{Rate, from_seconds},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub const VIDEO: &[&str] = &["mp4", "mov", "mkv", "avi", "webm", "m4v", "mpg", "mpeg", "ts", "mts", "gif"];
pub const AUDIO: &[&str] = &["mp3", "wav", "aac", "flac", "ogg", "oga", "opus", "m4a", "aif", "aiff"];
pub const IMAGE: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];

pub fn extension(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}
pub fn supported(p: &Path) -> bool {
    let e = extension(p);
    e == "svg" || [VIDEO, AUDIO, IMAGE].iter().any(|l| l.contains(&e.as_str()))
}

/// Size plus the start, middle and end of the content. Fast for large files and good enough to find duplicates.
pub fn fingerprint(p: &Path) -> Result<(u64, String)> {
    let mut f = std::fs::File::open(p)?;
    let size = f.metadata()?.len();
    let mut h = Sha256::new();
    h.update(size.to_le_bytes());
    const N: u64 = 1 << 20;
    let starts = if size <= 3 * N { vec![0] } else { vec![0, size / 2, size - N] };
    for s in starts {
        f.seek(SeekFrom::Start(s))?;
        let mut b = vec![];
        (&mut f).take(if size <= 3 * N { size } else { N }).read_to_end(&mut b)?;
        h.update(&b);
    }
    Ok((size, hex(&h.finalize())))
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn probe(path: &Path) -> Result<Media> {
    let meta = std::fs::metadata(path).map_err(|_| Error::NotFound(path.display().to_string()))?;
    if !meta.is_file() {
        return invalid(format!("{} is not a file.", path.display()));
    }
    let (size, fingerprint) = fingerprint(path)?;
    let mut m = Media {
        id: uuid::Uuid::new_v4().to_string(),
        name: path.file_name().and_then(|n| n.to_str()).unwrap_or("media").into(),
        path: path.to_string_lossy().into_owned(),
        size,
        fingerprint,
        ..Default::default()
    };
    let ext = extension(path);
    if ext == "svg" {
        let (w, h) = crate::shape::svg_size(path)?;
        return Ok(Media { kind: MediaKind::Svg, width: w, height: h, has_video: true, has_alpha: true, video_codec: "svg".into(), ..m });
    }
    let mut c = ffmpeg::command(&ffmpeg::ffprobe()?);
    c.args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"]);
    ffmpeg::guard(&mut c).arg(ffmpeg::url(path));
    let v: Value = serde_json::from_slice(&ffmpeg::output(c, 32 << 20)?)?;
    let empty = vec![];
    let streams = v["streams"].as_array().unwrap_or(&empty);
    let kind = |s: &Value, k: &str| s["codec_type"] == k;
    // Cover art of a song is a video stream too, but not one to edit.
    let video = streams.iter().find(|s| kind(s, "video") && s["disposition"]["attached_pic"] != 1);
    let audio = streams.iter().find(|s| kind(s, "audio"));
    let num = |x: &Value| x.as_str().and_then(|s| s.parse::<f64>().ok()).or(x.as_f64());
    let mut seconds = num(&v["format"]["duration"]).unwrap_or(0.0);
    if let Some(s) = video {
        let text = |k: &str| s[k].as_str().unwrap_or("").to_string();
        (m.width, m.height) = (s["width"].as_u64().unwrap_or(0) as u32, s["height"].as_u64().unwrap_or(0) as u32);
        if m.width == 0 || m.height == 0 {
            return invalid(format!("{} has no readable picture.", m.name));
        }
        if m.width > 16384 || m.height > 16384 {
            return invalid(format!("{} measures {}×{}. BakuEdit reads pictures up to 16384 pixels wide.", m.name, m.width, m.height));
        }
        let turn = s["side_data_list"]
            .as_array()
            .and_then(|l| l.iter().find_map(|d| num(&d["rotation"])))
            .or(num(&s["tags"]["rotate"]))
            .unwrap_or(0.0);
        if (turn.abs() / 90.0).round() as i64 % 2 == 1 {
            std::mem::swap(&mut m.width, &mut m.height);
        }
        // Pixels that are not square: widen the picture, as players do.
        if let Some(r) = s["sample_aspect_ratio"]
            .as_str()
            .and_then(|r| r.split_once(':'))
            .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
            && r.is_finite()
            && r > 0.0
            && (r - 1.0).abs() > 0.001
        {
            m.width = (m.width as f64 * r).round() as u32;
        }
        m.fps = Rate::parse(&text("avg_frame_rate")).or(Rate::parse(&text("r_frame_rate"))).unwrap_or_default();
        m.video_codec = text("codec_name");
        let pix = text("pix_fmt");
        m.has_alpha = pix.contains("rgba")
            || pix.contains("bgra")
            || pix.contains("argb")
            || pix.starts_with("yuva")
            || pix.starts_with("gbrap")
            || pix == "ya8"
            || pix == "pal8"
            || (s["tags"]["alpha_mode"] == "1" || s["tags"]["ALPHA_MODE"] == "1");
        m.color = [text("color_space"), text("color_range"), text("color_transfer")].join("/");
        m.has_video = true;
        if seconds <= 0.0 {
            seconds = num(&s["duration"]).unwrap_or(0.0);
        }
    }
    if let Some(s) = audio {
        m.has_audio = true;
        m.audio_codec = s["codec_name"].as_str().unwrap_or("").into();
        m.channels = s["channels"].as_u64().unwrap_or(0) as u32;
        m.sample_rate = num(&s["sample_rate"]).unwrap_or(0.0) as u32;
    }
    m.duration = from_seconds(seconds.max(0.0));
    m.kind = match (m.has_video, m.has_audio) {
        (true, _) if IMAGE.contains(&ext.as_str()) && (seconds <= 0.1 || ext != "webp") => MediaKind::Image,
        (true, _) => MediaKind::Video,
        (false, true) => MediaKind::Audio,
        _ => return invalid(format!("{} contains neither pictures nor sound that this FFmpeg can read.", m.name)),
    };
    if m.kind == MediaKind::Image {
        m.duration = 0;
    } else if m.duration <= 0 {
        return invalid(format!("The length of {} could not be determined. The file may be damaged.", m.name));
    }
    Ok(m)
}
