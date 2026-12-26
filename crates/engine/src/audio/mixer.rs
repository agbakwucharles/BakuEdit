//! Mixes a sequence. The result depends only on the project and the position, apart from the limiter and ducking,
//! which follow the sound. Both start fresh after a seek, and an export always starts at its beginning.

use super::{RATE, Sample, db, store::Store};
use crate::{
    anim::{self, value},
    error::Result,
    model::*,
    scene::transition_span,
    time::{Ticks, from_samples, to_samples},
};
use std::{collections::HashMap, sync::Arc};

/// Gains change at most once per step and are interpolated in between.
const STEP: usize = 256;
const LOOKAHEAD: usize = 256;
const CEILING: f32 = 0.966;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak(pub f32, pub f32);

pub struct Mixer {
    pub store: Arc<Store>,
    /// Next sample that the limiter reads
    at: i64,
    envelopes: HashMap<String, f32>,
    delay: Vec<Sample>,
    gain: f32,
    pub peaks: HashMap<String, Peak>,
    /// Clips whose sound was not ready and stayed silent
    pub missing: Vec<String>,
}

impl Mixer {
    pub fn new(store: Arc<Store>) -> Mixer {
        Mixer { store, at: 0, envelopes: HashMap::new(), delay: vec![], gain: 1.0, peaks: HashMap::new(), missing: vec![] }
    }

    pub fn seek(&mut self, sample: i64) {
        self.at = sample;
        self.envelopes.clear();
        self.delay.clear();
        self.gain = 1.0;
    }

    /// Continues from the last position. Returns finished stereo samples.
    pub fn read(&mut self, p: &Project, sequence: &str, n: usize) -> Result<Vec<Sample>> {
        self.missing.clear();
        self.peaks.clear();
        // The limiter looks ahead, so it reads a little more than it returns.
        while self.delay.len() < n + LOOKAHEAD {
            let mut b = vec![[0.0; 2]; STEP];
            if let Some(q) = p.sequence(sequence) {
                let at = self.at;
                self.sequence(p, q, at, &mut b, 0)?;
            }
            for s in &mut b {
                s[0] *= p.settings.master_volume as f32;
                s[1] *= p.settings.master_volume as f32;
            }
            self.at += STEP as i64;
            self.delay.extend(b);
        }
        let mut out = Vec::with_capacity(n);
        if p.settings.limiter {
            // The loudest sample ahead decides. A deque keeps this linear.
            let level = |s: &Sample| s[0].abs().max(s[1].abs());
            let mut ahead: std::collections::VecDeque<(usize, f32)> = Default::default();
            let mut next = 0;
            for i in 0..n {
                while next < i + LOOKAHEAD {
                    let v = level(&self.delay[next]);
                    while ahead.back().is_some_and(|b| b.1 <= v) {
                        ahead.pop_back();
                    }
                    ahead.push_back((next, v));
                    next += 1;
                }
                while ahead.front().is_some_and(|f| f.0 < i) {
                    ahead.pop_front();
                }
                let (j, v) = ahead.front().copied().unwrap_or((i, 0.0));
                let want = if v > CEILING { CEILING / v } else { 1.0 };
                if want < self.gain {
                    // Arrives exactly when the peak does
                    self.gain += (want - self.gain) / (j - i + 1) as f32;
                } else {
                    self.gain += (want - self.gain) * 0.0004;
                }
                let g = self.gain.min(CEILING / level(&self.delay[i]).max(CEILING));
                out.push([self.delay[i][0] * g, self.delay[i][1] * g]);
            }
        } else {
            out.extend_from_slice(&self.delay[..n]);
        }
        self.delay.drain(..n);
        let m = peak(&out);
        self.peaks.insert("master".into(), m);
        Ok(out)
    }

    fn sequence(&mut self, p: &Project, q: &Sequence, start: i64, out: &mut [Sample], depth: usize) -> Result<()> {
        if depth > 16 {
            return Ok(());
        }
        let solo = q.tracks.iter().any(|t| t.solo);
        let mut buses: Vec<(usize, Vec<Sample>)> = vec![];
        for (i, t) in q.tracks.iter().enumerate() {
            let keyed = q.tracks.iter().any(|o| o.duck.as_ref().is_some_and(|d| d.source == t.id));
            if t.muted || (solo && !t.solo) || (t.clips.is_empty() && !keyed) {
                continue;
            }
            let mut bus = vec![[0.0; 2]; out.len()];
            self.track(p, t, start, &mut bus, depth)?;
            let (l, r) = balance(t.volume, t.pan);
            for s in &mut bus {
                s[0] *= l;
                s[1] *= r;
            }
            buses.push((i, bus));
        }
        let dt = out.len() as f64 / RATE as f64;
        let ducks: Vec<Option<(f32, f32)>> = buses
            .iter()
            .map(|(i, _)| {
                let d = q.tracks[*i].duck.as_ref()?;
                let key = buses.iter().find(|(k, _)| q.tracks[*k].id == d.source).map_or(0.0, |(_, b)| rms(b));
                let want = if key > db(d.threshold_db) as f32 { db(-d.amount_db.abs()) as f32 } else { 1.0 };
                let e = self.envelopes.entry(q.tracks[*i].id.clone()).or_insert(1.0);
                let before = *e;
                let time = if want < before { d.attack } else { d.release };
                *e += (want - before) * (1.0 - (-dt / time.max(0.005)).exp()) as f32;
                Some((before, *e))
            })
            .collect();
        for ((i, bus), duck) in buses.iter_mut().zip(ducks) {
            if let Some((a, b)) = duck {
                let n = bus.len() as f32;
                for (k, s) in bus.iter_mut().enumerate() {
                    let g = a + (b - a) * k as f32 / n;
                    s[0] *= g;
                    s[1] *= g;
                }
            }
            if depth == 0 {
                let m = peak(bus);
                let e = self.peaks.entry(q.tracks[*i].id.clone()).or_default();
                *e = Peak(e.0.max(m.0), e.1.max(m.1));
            }
            for (o, s) in out.iter_mut().zip(bus.iter()) {
                o[0] += s[0];
                o[1] += s[1];
            }
        }
        Ok(())
    }

    fn track(&mut self, p: &Project, t: &Track, start: i64, out: &mut [Sample], depth: usize) -> Result<()> {
        let end = start + out.len() as i64;
        let live: Vec<&Clip> = t.clips.iter().filter(|c| !c.disabled && !c.audio.muted).collect();
        for c in &live {
            // Neighbors that touch may overlap during a transition.
            let prev = live.iter().find(|q| q.end() == c.start).copied();
            let next = live.iter().find(|q| q.start == c.end()).copied();
            let head = transition_span(prev, c);
            let tail = next.and_then(|n| transition_span(Some(c), n)).or_else(|| {
                let d = c.transition_out.as_ref()?.duration.min(c.duration);
                (d > 0).then_some((c.end() - d, c.end()))
            });
            let from = head.map_or(c.start, |h| h.0.min(c.start));
            let to = tail.map_or(c.end(), |x| x.1.max(c.end()));
            if to_samples(to, RATE) <= start || to_samples(from, RATE) >= end {
                continue;
            }
            let mut a = 0;
            while a < out.len() {
                let n = STEP.min(out.len() - a);
                let (s0, s1) = (start + a as i64, start + (a + n) as i64);
                let (g0, g1) = (gain(c, s0, from, to, head, tail), gain(c, s1, from, to, head, tail));
                if g0 != (0.0, 0.0) || g1 != (0.0, 0.0) {
                    let mut b = vec![[0.0; 2]; n];
                    if self.clip(p, c, s0, &mut b, depth)? {
                        let (lo, hi) = (to_samples(from, RATE), to_samples(to, RATE));
                        for (i, (o, s)) in out[a..a + n].iter_mut().zip(&b).enumerate() {
                            if s0 + (i as i64) < lo || s0 + i as i64 >= hi {
                                continue;
                            }
                            let k = i as f32 / n as f32;
                            o[0] += s[0] * (g0.0 + (g1.0 - g0.0) * k);
                            o[1] += s[1] * (g0.1 + (g1.1 - g0.1) * k);
                        }
                    }
                }
                a += n;
            }
        }
        Ok(())
    }

    /// Raw samples of a clip at its own speed. Returns whether it has any.
    fn clip(&mut self, p: &Project, c: &Clip, s0: i64, out: &mut [Sample], depth: usize) -> Result<bool> {
        if c.freeze {
            return Ok(false);
        }
        let base = to_samples(c.start, RATE);
        let source = |s: i64| -> f64 {
            let t = from_samples(s - base, RATE);
            // Straight playback stays on whole samples.
            if c.speed == 1.0 && c.ramp.is_empty() && !c.reversed {
                return (s - base + to_samples(c.source_in, RATE)) as f64;
            }
            anim::source_time(c, t) as f64 * RATE as f64 / crate::time::TICKS_PER_SECOND as f64
        };
        let (p0, p1) = (source(s0), source(s0 + out.len() as i64));
        match c.kind {
            ClipKind::Media => {
                let Some(m) = c.media.as_deref().and_then(|m| p.media_by_id(m)).filter(|m| m.has_audio && m.placeholder.is_none()) else {
                    return Ok(false);
                };
                let Some(a) = self.store.get(c, m) else {
                    if !self.missing.contains(&c.id) {
                        self.missing.push(c.id.clone());
                    }
                    return Ok(false);
                };
                let map = |x: f64| (x - a.offset as f64) / a.rate;
                resample(map(p0), map(p1), out, |start, b| a.pcm.read(start, b))?;
                Ok(true)
            }
            ClipKind::Sequence if depth < 16 => {
                let Some(q) = c.sequence.as_deref().and_then(|s| p.sequence(s)) else { return Ok(false) };
                resample(p0, p1, out, |start, b| self.sequence(p, q, start, b, depth + 1))?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

/// Fills `out` with the samples from `p0` to `p1`, forwards or backwards, at any rate.
fn resample(p0: f64, p1: f64, out: &mut [Sample], mut read: impl FnMut(i64, &mut [Sample]) -> Result<()>) -> Result<()> {
    let n = out.len();
    if p0.fract() == 0.0 && p1 - p0 == n as f64 {
        return read(p0 as i64, out);
    }
    let first = p0.min(p1).floor() as i64 - 1;
    let last = p0.max(p1).ceil() as i64 + 2;
    let mut b = vec![[0.0; 2]; (last - first + 1).clamp(4, 1 << 20) as usize];
    read(first, &mut b)?;
    let step = (p1 - p0) / n as f64;
    for (i, o) in out.iter_mut().enumerate() {
        let x = p0 + step * i as f64 - first as f64;
        let k = (x.floor() as usize).clamp(1, b.len() - 3);
        let f = (x - k as f64) as f32;
        for c in 0..2 {
            let (a, b, c2, d) = (b[k - 1][c], b[k][c], b[k + 1][c], b[k + 2][c]);
            // Catmull-Rom
            o[c] = b + 0.5 * f * (c2 - a + f * (2.0 * a - 5.0 * b + 4.0 * c2 - d + f * (3.0 * (b - c2) + d - a)));
        }
    }
    Ok(())
}

fn balance(volume: f64, pan: f64) -> (f32, f32) {
    let v = volume.clamp(0.0, 8.0);
    ((v * (1.0 - pan).clamp(0.0, 1.0)) as f32, (v * (1.0 + pan).clamp(0.0, 1.0)) as f32)
}

fn gain(c: &Clip, s: i64, from: Ticks, to: Ticks, head: Option<(Ticks, Ticks)>, tail: Option<(Ticks, Ticks)>) -> (f32, f32) {
    let t = from_samples(s, RATE);
    if t < from - 4_000_000 || t > to + 4_000_000 {
        return (0.0, 0.0);
    }
    let at = (t - c.start).clamp(0, c.duration);
    let a = &c.audio;
    let mut v = value(c, "volume", at, a.volume) * db(value(c, "gainDb", at, a.gain_db));
    // Equal power keeps a crossfade as loud as its two sides.
    let ramp = |(x, y): (Ticks, Ticks)| (((t - x) as f64 / (y - x) as f64).clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2).sin_cos();
    if let Some(h) = head {
        v *= ramp(h).0;
    }
    if let Some(x) = tail {
        v *= ramp(x).1;
    }
    if a.fade_in > 0 {
        v *= (at as f64 / a.fade_in as f64).clamp(0.0, 1.0);
    }
    if a.fade_out > 0 {
        v *= ((c.duration - at) as f64 / a.fade_out as f64).clamp(0.0, 1.0);
    }
    balance(v, value(c, "pan", at, a.pan))
}

fn rms(b: &[Sample]) -> f32 {
    (b.iter().map(|s| (s[0] * s[0] + s[1] * s[1]) / 2.0).sum::<f32>() / b.len().max(1) as f32).sqrt()
}
pub fn peak(b: &[Sample]) -> Peak {
    b.iter().fold(Peak::default(), |p, s| Peak(p.0.max(s[0].abs()), p.1.max(s[1].abs())))
}

/// All clips with sound, nested sequences included. An export prepares them before it starts.
pub fn sounding(p: &Project, sequence: &str) -> Vec<(Clip, Media)> {
    fn walk(p: &Project, id: &str, out: &mut Vec<(Clip, Media)>, depth: usize) {
        let Some(q) = p.sequence(id).filter(|_| depth < 16) else { return };
        for t in q.tracks.iter().filter(|t| !t.muted) {
            for c in t.clips.iter().filter(|c| !c.disabled && !c.audio.muted) {
                if let Some(m) = c.media.as_deref().and_then(|m| p.media_by_id(m)).filter(|m| m.has_audio && m.placeholder.is_none()) {
                    out.push((c.clone(), m.clone()));
                }
                if let Some(s) = &c.sequence {
                    walk(p, s, out, depth + 1);
                }
            }
        }
    }
    let mut out = vec![];
    walk(p, sequence, &mut out, 0);
    out
}
