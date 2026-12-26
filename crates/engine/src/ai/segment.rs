//! Finds the main subject of pictures with U²-Net. The network runs in Rust on the processor, without other software.

use super::frames;
use crate::{
    error::{Error, Result},
    jobs::Handle,
    model::{Media, MediaKind},
    time::{Ticks, seconds},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use tract_onnx::prelude::*;

const N: usize = 320;
type Net = Arc<TypedRunnableModel>;

fn load(path: &Path) -> Result<Net> {
    let e = |x: TractError| Error::Invalid(format!("The model could not be loaded: {x}"));
    tract_onnx::onnx()
        .model_for_path(path)
        .map_err(e)?
        .with_input_fact(0, f32::fact([1, 3, N, N]).into())
        .map_err(e)?
        .with_outputs_by_name(["1959"])
        .or_else(|_| {
            // The name differs between exports. The first output is the finest one.
            tract_onnx::onnx().model_for_path(path)?.with_input_fact(0, f32::fact([1, 3, N, N]).into())
        })
        .map_err(e)?
        .into_optimized()
        .map_err(e)?
        .into_runnable()
        .map_err(e)
}

fn infer(net: &Net, rgb: &[u8]) -> Result<Vec<u8>> {
    let e = |x: TractError| Error::Invalid(format!("The model failed: {x}"));
    let top = rgb.iter().copied().max().unwrap_or(255).max(1) as f32;
    let (mean, std) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
    let input =
        tract_ndarray::Array4::from_shape_fn((1, 3, N, N), |(_, c, y, x)| (rgb[(y * N + x) * 3 + c] as f32 / top - mean[c]) / std[c]);
    let out = net.run(tvec!(Tensor::from(input).into())).map_err(e)?;
    let v = out[0].to_plain_array_view::<f32>().map_err(e)?;
    let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
    // The usual stretch to the full range, except when nothing stands out: then it would invent a subject.
    let span = if hi < 0.15 { 1.0 } else { hi - lo };
    let lo = if hi < 0.15 { 0.0 } else { lo };
    Ok(v.iter().take(N * N).map(|x| ((x - lo) / span * 255.0).clamp(0.0, 255.0) as u8).collect())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Meta {
    size: u32,
    first: i64,
    count: i64,
}

/// Masks of consecutive frames in one file
pub struct MaskFile {
    file: File,
    meta: Meta,
}
impl MaskFile {
    pub fn open(dir: &str) -> Result<MaskFile> {
        let d = Path::new(dir);
        Ok(MaskFile { meta: serde_json::from_str(&std::fs::read_to_string(d.join("meta.json"))?)?, file: File::open(d.join("masks.bin"))? })
    }
    /// The mask as RGBA. Frames outside of the analyzed range use the nearest one.
    pub fn read(&mut self, frame: i64) -> Result<(u32, u32, Vec<u8>)> {
        let n = self.meta.size as usize;
        let i = (frame - self.meta.first).clamp(0, self.meta.count - 1);
        let mut b = vec![0; n * n];
        self.file.seek(SeekFrom::Start(i as u64 * b.len() as u64))?;
        self.file.read_exact(&mut b)?;
        Ok((self.meta.size, self.meta.size, b.iter().flat_map(|v| [*v, *v, *v, 255]).collect()))
    }
}

/// Runs the network over a range of the source and returns the folder with the masks.
pub fn cutout(cache: &Path, model: &Path, m: &Media, from: Ticks, to: Ticks, h: &Handle) -> Result<PathBuf> {
    let (first, last) = if m.kind == MediaKind::Image {
        (0, 0)
    } else {
        (m.fps.ticks_to_frame(from.max(0)), m.fps.ticks_to_frame(to.clamp(1, m.duration) - 1))
    };
    let count = (last - first + 1).max(1);
    let dir = cache.join("masks").join(format!("{}-{first}-{count}", m.fingerprint));
    if dir.join("meta.json").is_file() {
        return Ok(dir);
    }
    h.detail("Loading the model");
    let net = load(model)?;
    std::fs::create_dir_all(&dir)?;
    let r = (|| {
        let mut f = std::io::BufWriter::new(File::create(dir.join("masks.bin"))?);
        let mut done = 0i64;
        let mut before: Option<Vec<u8>> = None;
        let began = std::time::Instant::now();
        frames(m, first, count, N as u32, N as u32, "rgb24", 3, h, |_, rgb| {
            let mut a = infer(&net, rgb)?;
            // A little of the previous mask calms flicker between frames.
            if let Some(b) = &before {
                a.iter_mut().zip(b).for_each(|(x, y)| *x = ((*x as u16 * 3 + *y as u16 + 2) / 4) as u8);
            }
            f.write_all(&a)?;
            before = Some(a);
            done += 1;
            h.progress(
                done as f64 / count as f64,
                format!("Frame {done} of {count}, {:.1} per second", done as f64 / began.elapsed().as_secs_f64()),
            );
            Ok(true)
        })?;
        f.flush()?;
        std::fs::write(dir.join("meta.json"), serde_json::to_string(&Meta { size: N as u32, first, count: done })?)?;
        Ok(())
    })();
    if r.is_err() {
        drop(std::fs::remove_dir_all(&dir));
    }
    r.map(|_| dir)
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Center {
    pub t: Ticks,
    pub x: f64,
    pub y: f64,
}

/// Where the subject is, twice per second and smoothed, for reframing
pub fn centers(model: &Path, m: &Media, from: Ticks, to: Ticks, h: &Handle) -> Result<Vec<Center>> {
    let net = load(model)?;
    let mut slow = m.clone();
    slow.fps = crate::time::Rate::new(2, 1);
    let first = slow.fps.ticks_to_frame(from);
    let count = ((seconds(to - from) * 2.0).ceil() as i64).max(1);
    let mut out: Vec<Center> = vec![];
    frames(&slow, first, count, N as u32, N as u32, "rgb24", 3, h, |i, rgb| {
        let a = infer(&net, rgb)?;
        let (mut s, mut x, mut y) = (0f64, 0f64, 0f64);
        for (k, v) in a.iter().enumerate().filter(|(_, v)| **v > 96) {
            s += *v as f64;
            x += *v as f64 * (k % N) as f64;
            y += *v as f64 * (k / N) as f64;
        }
        let last = out.last().copied();
        // Without a clear subject the picture stays where it was.
        let (cx, cy) = if s > 255.0 * 300.0 { (x / s / N as f64, y / s / N as f64) } else { last.map_or((0.5, 0.5), |l| (l.x, l.y)) };
        out.push(Center { t: slow.fps.frame_to_ticks(i), x: cx, y: cy });
        h.progress((i - first + 1) as f64 / count as f64, "Looking for the subject");
        Ok(true)
    })?;
    let raw = out.clone();
    for (i, c) in out.iter_mut().enumerate() {
        let w = &raw[i.saturating_sub(2)..(i + 3).min(raw.len())];
        c.x = w.iter().map(|p| p.x).sum::<f64>() / w.len() as f64;
        c.y = w.iter().map(|p| p.y).sum::<f64>() / w.len() as f64;
    }
    Ok(out)
}
