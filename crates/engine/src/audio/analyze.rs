//! Measures sound: beats, silence, loudness and waveforms. Everything runs on this computer, without a model.

use super::{RATE, Sample, store::Pcm};
use crate::{
    error::{Error, Result},
    ffmpeg,
    jobs::Cancel,
    time::{Ticks, from_samples, from_seconds},
};
use serde::Serialize;
use std::path::Path;

const HOP: usize = 512;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Beats {
    pub bpm: f64,
    /// 0 to 1. Low for speech and free rhythm.
    pub confidence: f64,
    pub beats: Vec<Ticks>,
}

/// How suddenly the sound gets louder, over time. Low and high frequencies count separately, so a bass drum
/// under a melody is still found.
fn onsets(pcm: &Pcm, cancel: &Cancel) -> Result<Vec<f32>> {
    let mut out = vec![];
    let mut b = vec![[0f32; 2]; HOP];
    let (mut low, mut mid) = (0f32, 0f32);
    let mut prev = [-12f32; 3];
    let n = pcm.frames / HOP as i64;
    for i in 0..n {
        if i % 4096 == 0 {
            cancel.check()?;
        }
        pcm.read(i * HOP as i64, &mut b)?;
        let mut e = [0f32; 3];
        for s in &b {
            let x = (s[0] + s[1]) * 0.5;
            low += (x - low) * 0.02;
            mid += (x - mid) * 0.25;
            for (k, v) in [low, mid - low, x - mid].into_iter().enumerate() {
                e[k] += v * v;
            }
        }
        let mut flux = 0.0;
        for k in 0..3 {
            let l = (e[k] / HOP as f32 + 1e-7).ln();
            flux += (l - prev[k]).max(0.0) * [1.4, 1.0, 0.7][k];
            prev[k] = l;
        }
        out.push(flux);
    }
    // Remove the slow part, so that a crescendo is not one long beat.
    let w = 24;
    let mut sum = vec![0f64; out.len() + 1];
    for (i, v) in out.iter().enumerate() {
        sum[i + 1] = sum[i] + *v as f64;
    }
    Ok((0..out.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(w), (i + w + 1).min(out.len()));
            (out[i] - ((sum[b] - sum[a]) / (b - a) as f64) as f32).max(0.0)
        })
        .collect())
}

pub fn beats(pcm: &Pcm, cancel: &Cancel) -> Result<Beats> {
    let o = onsets(pcm, cancel)?;
    let fps = RATE as f64 / HOP as f64;
    let energy: f64 = o.iter().map(|v| (*v as f64).powi(2)).sum();
    if o.len() < (fps * 3.0) as usize || energy < 1e-3 {
        return Ok(Beats::default());
    }
    let auto = |lag: f64| -> f64 {
        let (k, f) = (lag.floor() as usize, lag.fract());
        if k + 1 >= o.len() {
            return 0.0;
        }
        let m = o.len() - k - 1;
        (0..m).map(|i| o[i] as f64 * (o[i + k] as f64 * (1.0 - f) + o[i + k + 1] as f64 * f)).sum::<f64>() / m as f64
    };
    let mut best = (0.0, 120.0);
    let mut bpm = 60.0;
    while bpm <= 200.0 {
        let lag = 60.0 * fps / bpm;
        // The multiples must fit too. The weight prefers a tempo that people tap to.
        let score = (auto(lag) + 0.5 * auto(lag * 2.0) + 0.25 * auto(lag * 4.0)) * (-0.5 * ((bpm / 118.0f64).log2() / 0.75).powi(2)).exp();
        if score > best.0 {
            best = (score, bpm);
        }
        bpm += 0.25;
    }
    // A second, finer pass over long distances, where small errors add up
    let around = best.1;
    let mut fine = (0.0, around);
    let far = [8.0, 16.0, 32.0].into_iter().filter(|m| 60.0 * fps / around * m < o.len() as f64 * 0.6).fold(4.0, f64::max);
    let mut b = around - 0.6;
    while b <= around + 0.6 {
        let lag = 60.0 * fps / b;
        let s = auto(lag * far) + auto(lag * far / 2.0);
        if s > fine.0 {
            fine = (s, b);
        }
        b += 0.02;
    }
    let bpm = fine.1;
    let period = 60.0 * fps / bpm;
    // Best path of beats that are about one period apart
    let n = o.len();
    let mut score = vec![0f64; n];
    let mut from = vec![usize::MAX; n];
    let (lo, hi) = ((period * 0.75) as usize, (period * 1.3) as usize + 1);
    let level = (energy / n as f64).sqrt();
    for i in 0..n {
        let mut s = (0.0, usize::MAX);
        for d in lo..=hi.min(i) {
            let v = score[i - d] - 6.0 * (d as f64 / period).ln().powi(2) * 16.0;
            if v > s.0 {
                s = (v, i - d);
            }
        }
        score[i] = o[i] as f64 / level + s.0;
        from[i] = s.1;
    }
    let tail = n.saturating_sub(hi);
    let mut i = (tail..n).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap_or(n - 1);
    let mut beats = vec![];
    while i != usize::MAX {
        beats.push(from_samples((i * HOP) as i64, RATE));
        i = from[i];
    }
    beats.reverse();
    let zero = auto(0.0).max(1e-9);
    Ok(Beats { bpm: (bpm * 10.0).round() / 10.0, confidence: (auto(period) / zero * 2.0).clamp(0.0, 1.0), beats })
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Span {
    pub start: Ticks,
    pub end: Ticks,
}

/// Quiet parts that last at least `min` seconds
pub fn silence(pcm: &Pcm, threshold_db: f64, min: f64, cancel: &Cancel) -> Result<Vec<Span>> {
    let limit = super::db(threshold_db) as f32;
    let mut out = vec![];
    let mut b = vec![[0f32; 2]; 480];
    let mut open: Option<i64> = None;
    let n = (pcm.frames + 479) / 480;
    let mut close = |a: i64, z: i64| {
        if (z - a) as f64 * 0.01 >= min {
            out.push(Span { start: from_samples(a * 480, RATE), end: from_samples((z * 480).min(pcm.frames), RATE) });
        }
    };
    for i in 0..n {
        if i % 8192 == 0 {
            cancel.check()?;
        }
        pcm.read(i * 480, &mut b)?;
        let quiet = b.iter().all(|s| s[0].abs() < limit && s[1].abs() < limit);
        match (quiet, open) {
            (true, None) => open = Some(i),
            (false, Some(a)) => {
                close(a, i);
                open = None;
            }
            _ => {}
        }
    }
    if let Some(a) = open {
        close(a, n);
    }
    Ok(out)
}

/// Peaks for drawing: 100 pairs per second, lowest and highest value from -127 to 127
pub fn waveform(pcm: &Pcm, cancel: &Cancel) -> Result<Vec<i8>> {
    let n = pcm.frames / 480 + 1;
    let mut out = Vec::with_capacity(n as usize * 2);
    let mut b: Vec<Sample> = vec![[0.0; 2]; 480];
    for i in 0..n {
        if i % 8192 == 0 {
            cancel.check()?;
        }
        pcm.read(i * 480, &mut b)?;
        let (lo, hi) = b.iter().map(|s| (s[0] + s[1]) * 0.5).fold((0f32, 0f32), |(a, z), v| (a.min(v), z.max(v)));
        out.push((lo.max(-1.0) * 127.0) as i8);
        out.push((hi.min(1.0) * 127.0) as i8);
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Loudness {
    /// LUFS
    pub integrated: f64,
    /// dBTP
    pub peak: f64,
    pub range: f64,
}

/// Loudness after EBU R 128
pub fn loudness(path: &Path, from: f64, length: f64, cancel: &Cancel) -> Result<Loudness> {
    let mut c = ffmpeg::base()?;
    c.args(["-v", "info", "-nostats", "-ss", &format!("{from:.4}"), "-t", &format!("{length:.4}")]);
    if path.extension().is_some_and(|e| e == "pcm") {
        c.args(["-f", "f32le", "-ar", "48000", "-ac", "2"]);
    } else {
        ffmpeg::guard(&mut c);
    }
    c.arg("-i").arg(ffmpeg::url(path)).args(["-map", "0:a:0", "-af", "ebur128=peak=true:framelog=quiet", "-f", "null", "-"]);
    let m = ffmpeg::run(c, cancel, |_| {})?;
    let get = |k: &str| m.lines().rev().find_map(|l| l.trim().strip_prefix(k)?.split_whitespace().next()?.parse::<f64>().ok());
    match (get("I:"), get("Peak:")) {
        (Some(integrated), peak) => {
            Ok(Loudness { integrated, peak: peak.unwrap_or(f64::NEG_INFINITY).max(-120.0), range: get("LRA:").unwrap_or(0.0) })
        }
        _ => Err(Error::Audio("The loudness could not be measured.".into())),
    }
}

/// Cuts between scenes, in seconds from the start of the file
pub fn scenes(path: &Path, threshold: f64, cancel: &Cancel, progress: impl FnMut(f64) + Send) -> Result<Vec<Ticks>> {
    let mut c = ffmpeg::base()?;
    c.args(["-v", "info", "-nostats"]);
    let list = tempfile::NamedTempFile::new()?;
    // The path goes into a filter, where some characters have a meaning. A plain name in the temporary folder avoids that.
    let dir = list.path().parent().expect("in a folder").to_path_buf();
    let name = list.path().file_name().expect("has a name").to_string_lossy().into_owned();
    ffmpeg::guard(&mut c).arg("-i").arg(ffmpeg::url(&std::path::absolute(path)?)).args([
        "-map",
        "0:V:0",
        "-an",
        "-vf",
        &format!("scale=320:-2,select='gt(scene,{threshold:.3})',metadata=print:file={name}"),
        "-f",
        "null",
        "-",
    ]);
    c.current_dir(dir);
    ffmpeg::run(c, cancel, progress)?;
    let s = std::fs::read_to_string(list.path())?;
    Ok(s.lines().filter_map(|l| l.split("pts_time:").nth(1)?.trim().parse::<f64>().ok()).map(from_seconds).collect())
}
