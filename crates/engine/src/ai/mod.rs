//! Optional analysis that runs on this computer. Models are downloaded only when the user asks for them.

pub mod segment;
pub mod stabilize;
pub mod track;
pub mod transcribe;

use crate::{
    error::{Error, Result},
    ffmpeg,
    jobs::Handle,
    library::{download, sha256_file},
    model::Media,
};
use serde::Serialize;
use std::{
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub purpose: &'static str,
    pub version: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub license: &'static str,
    pub source: &'static str,
    /// Rough need for free memory in MB
    pub memory: u32,
    pub note: &'static str,
}

macro_rules! whisper {
    ($id:literal, $file:literal, $name:literal, $size:literal, $sha:literal, $mem:literal, $note:literal) => {
        Model {
            id: $id,
            name: $name,
            purpose: "captions",
            version: "5359861c739e955e79d9a303bcbc70fb988958b1",
            url: concat!("https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/", $file),
            size: $size,
            sha256: $sha,
            license: "MIT",
            source: "OpenAI Whisper, converted by whisper.cpp",
            memory: $mem,
            note: $note,
        }
    };
}
pub const MODELS: [Model; 6] = [
    whisper!(
        "whisper-tiny",
        "ggml-tiny.bin",
        "Whisper tiny",
        77691713,
        "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
        400,
        "Fastest, many mistakes"
    ),
    whisper!(
        "whisper-base",
        "ggml-base.bin",
        "Whisper base",
        147951465,
        "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
        500,
        "Fast, good for clear speech"
    ),
    whisper!(
        "whisper-small",
        "ggml-small.bin",
        "Whisper small",
        487601967,
        "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
        1000,
        "Good balance"
    ),
    whisper!(
        "whisper-medium",
        "ggml-medium.bin",
        "Whisper medium",
        1533763059,
        "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
        2600,
        "Accurate, slow without a graphics card"
    ),
    whisper!(
        "whisper-turbo",
        "ggml-large-v3-turbo-q5_0.bin",
        "Whisper large v3 turbo",
        574041195,
        "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        1600,
        "Most accurate for its size"
    ),
    Model {
        id: "u2netp",
        name: "U²-Net small",
        purpose: "cutout",
        version: "v0.0.0",
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx",
        size: 4574861,
        sha256: "309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8",
        license: "Apache-2.0",
        source: "U²-Net by Xuebin Qin and others, ONNX file from the rembg project",
        memory: 400,
        note: "Finds the main subject. Fine hair is approximate.",
    },
];

pub fn model(id: &str) -> Result<&'static Model> {
    MODELS.iter().find(|m| m.id == id).ok_or_else(|| Error::NotFound(format!("The model {id}")))
}
pub fn path(dir: &Path, m: &Model) -> PathBuf {
    dir.join(format!("{}-{}.{}", m.id, &m.sha256[..8], m.url.rsplit('.').next().unwrap_or("bin")))
}
pub fn need(dir: &Path, id: &str) -> Result<PathBuf> {
    let m = model(id)?;
    let p = path(dir, m);
    if p.is_file() {
        Ok(p)
    } else {
        Err(Error::Unavailable(format!(
            "The model {} is not installed. It is a download of {:.0} MB in the settings under Local AI.",
            m.name,
            m.size as f64 / 1e6
        )))
    }
}
pub fn install(dir: &Path, id: &str, h: &Handle) -> Result<PathBuf> {
    let m = model(id)?;
    let p = path(dir, m);
    if !p.is_file() {
        download::file(m.url, &p, m.size, m.sha256, h)?;
    }
    Ok(p)
}
/// Uses a file that the user downloaded elsewhere, if it is exactly the expected one.
pub fn import(dir: &Path, id: &str, from: &Path, h: &Handle) -> Result<PathBuf> {
    let m = model(id)?;
    if !sha256_file(from, &h.cancel)?.eq_ignore_ascii_case(m.sha256) {
        return crate::error::invalid(format!("This is not the expected file for {}.", m.name));
    }
    std::fs::create_dir_all(dir)?;
    let p = path(dir, m);
    std::fs::copy(from, &p)?;
    Ok(p)
}

/// Decodes a range of a video as small raw frames and hands them over one by one. `f` returns false to stop.
#[allow(clippy::too_many_arguments)]
pub(crate) fn frames(
    m: &Media,
    first: i64,
    count: i64,
    w: u32,
    h: u32,
    format: &str,
    channels: usize,
    job: &Handle,
    mut f: impl FnMut(i64, &[u8]) -> Result<bool>,
) -> Result<()> {
    let mut c = ffmpeg::base()?;
    if first > 0 {
        c.args(["-ss", &format!("{:.7}", (first as f64 - 0.25) / m.fps.as_f64())]);
    }
    ffmpeg::guard(&mut c).arg("-i").arg(ffmpeg::url(Path::new(&m.path)));
    let rate =
        if m.kind == crate::model::MediaKind::Image { String::new() } else { format!("fps={}/{}:start_time=0,", m.fps.num, m.fps.den) };
    c.args([
        "-map",
        "0:V:0",
        "-an",
        "-vf",
        &format!("{rate}scale={w}:{h}:flags=area,format={format}"),
        "-frames:v",
        &count.to_string(),
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    let mut child = ffmpeg::Guard(c.spawn()?);
    let mut messages = ffmpeg::Messages::collect(&mut child.0);
    let mut out = child.0.stdout.take().expect("piped");
    let mut b = vec![0u8; w as usize * h as usize * channels];
    for i in 0..count {
        job.cancel.check()?;
        if out.read_exact(&mut b).is_err() {
            if i == 0 {
                drop(out);
                drop(child.0.wait());
                return Err(Error::Ffmpeg(ffmpeg::explain(&messages.text())));
            }
            break;
        }
        if !f(first + i, &b)? {
            break;
        }
    }
    Ok(())
}
