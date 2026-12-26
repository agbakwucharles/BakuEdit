//! Follows a region through a video by comparing brightness patterns. No model is needed.

use super::frames;
use crate::{
    error::{Result, invalid},
    jobs::Handle,
    model::Media,
    time::Ticks,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Region {
    /// Center and size as shares of the picture
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Point {
    /// Position in the source
    pub t: Ticks,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    /// Similarity from 0 to 1
    pub score: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct Path {
    pub points: Vec<Point>,
    /// Whether the region was lost before the end
    pub lost: bool,
}

struct Gray<'a> {
    w: usize,
    h: usize,
    d: &'a [u8],
}
impl Gray<'_> {
    fn at(&self, x: f64, y: f64) -> f32 {
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f64 - 0.001), y.clamp(0.0, (self.h - 1) as f64 - 0.001));
        let (i, j, fx, fy) = (x as usize, y as usize, x.fract() as f32, y.fract() as f32);
        let p = |i: usize, j: usize| self.d[j * self.w + i] as f32;
        (p(i, j) * (1.0 - fx) + p(i + 1, j) * fx) * (1.0 - fy) + (p(i, j + 1) * (1.0 - fx) + p(i + 1, j + 1) * fx) * fy
    }
}

const G: usize = 24;
type Patch = [f32; G * G];

fn sample(g: &Gray, cx: f64, cy: f64, w: f64, h: f64) -> Patch {
    let mut p = [0.0; G * G];
    for j in 0..G {
        for i in 0..G {
            p[j * G + i] = g.at(cx + ((i as f64 + 0.5) / G as f64 - 0.5) * w, cy + ((j as f64 + 0.5) / G as f64 - 0.5) * h);
        }
    }
    // Without mean and contrast, a change of light matters less.
    let m = p.iter().sum::<f32>() / p.len() as f32;
    p.iter_mut().for_each(|v| *v -= m);
    let n = p.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
    p.iter_mut().for_each(|v| *v /= n);
    p
}
fn similar(a: &Patch, b: &Patch) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub fn track(m: &Media, r: Region, from: Ticks, to: Ticks, job: &Handle) -> Result<Path> {
    if !(r.w > 0.005 && r.h > 0.005 && r.w <= 1.0 && r.h <= 1.0) {
        return invalid("Draw a larger region around the object.");
    }
    let k = (640.0 / m.width as f64).min(1.0);
    let (w, h) = (((m.width as f64 * k) as usize / 2 * 2).max(16), ((m.height as f64 * k) as usize / 2 * 2).max(16));
    let (first, last) = (m.fps.ticks_to_frame(from.max(0)), m.fps.ticks_to_frame(to.clamp(1, m.duration) - 1));
    let count = (last - first + 1).max(1);
    let (rw, rh) = (r.w * w as f64, r.h * h as f64);
    let (mut x, mut y, mut s) = (r.x * w as f64, r.y * h as f64, 1.0f64);
    let (mut vx, mut vy) = (0.0, 0.0);
    let mut original: Option<Patch> = None;
    let mut current: Patch = [0.0; G * G];
    let mut out = Path { points: vec![], lost: false };
    frames(m, first, count, w as u32, h as u32, "gray", 1, job, |n, d| {
        let g = Gray { w, h, d };
        let Some(o) = original else {
            let p = sample(&g, x, y, rw, rh);
            if p.iter().fold(0f32, |a, v| a.max(v.abs())) < 0.02 && similar(&p, &p) < 0.5 {
                return invalid("The region has no pattern to follow. Choose one with visible detail.");
            }
            original = Some(p);
            current = p;
            out.points.push(Point { t: m.fps.frame_to_ticks(n), x: r.x, y: r.y, scale: 1.0, score: 1.0 });
            return Ok(true);
        };
        // The first look and the latest one together: one resists drift, the other follows changes.
        let score = |x: f64, y: f64, s: f64| {
            let p = sample(&g, x, y, rw * s, rh * s);
            similar(&p, &o) * 0.5 + similar(&p, &current) * 0.5
        };
        let (px, py) = (x + vx, y + vy);
        let reach = (rw.max(rh) * 0.6 + 6.0).min(90.0);
        let mut step = (rw.min(rh) / 10.0).clamp(1.0, 5.0);
        let mut best = (score(px, py, s), px, py, s);
        let k = (reach / step) as i32;
        for j in -k..=k {
            for i in -k..=k {
                let (a, b) = (px + i as f64 * step, py + j as f64 * step);
                let v = score(a, b, s);
                if v > best.0 {
                    best = (v, a, b, s);
                }
            }
        }
        while step > 0.06 {
            step /= 2.0;
            for _ in 0..3 {
                let c = best;
                for (i, j) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, 1.0)] {
                    let v = score(c.1 + i * step, c.2 + j * step, c.3);
                    if v > best.0 {
                        best = (v, c.1 + i * step, c.2 + j * step, c.3);
                    }
                }
                if best.0 <= c.0 {
                    break;
                }
            }
        }
        for f in [0.985, 1.015] {
            let q = (s * f).clamp(0.3, 4.0);
            let v = score(best.1, best.2, q);
            // Only a clear gain changes the size, or noise would make it wander.
            if v > best.0 + 0.002 {
                best = (v, best.1, best.2, q);
            }
        }
        if best.0 < 0.45 || !(0.0..=w as f64).contains(&best.1) || !(0.0..=h as f64).contains(&best.2) {
            out.lost = true;
            return Ok(false);
        }
        (vx, vy) = ((best.1 - x) * 0.7, (best.2 - y) * 0.7);
        (x, y, s) = (best.1, best.2, best.3);
        let p = sample(&g, x, y, rw * s, rh * s);
        if best.0 > 0.7 {
            current.iter_mut().zip(p).for_each(|(a, b)| *a = *a * 0.85 + b * 0.15);
        }
        out.points.push(Point { t: m.fps.frame_to_ticks(n), x: x / w as f64, y: y / h as f64, scale: s, score: best.0 as f64 });
        job.progress((n - first + 1) as f64 / count as f64, format!("Frame {} of {count}", n - first + 1));
        Ok(true)
    })?;
    Ok(out)
}
