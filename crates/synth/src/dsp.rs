//! Building blocks: random numbers, oscillators, filters, space and dynamics. Everything is deterministic.

use std::f32::consts::{PI, TAU};

pub const SR: f32 = 48_000.0;
pub type Mono = Vec<f32>;
pub type Stereo = Vec<[f32; 2]>;

/// SplitMix64. The same seed gives the same sound on every computer.
#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: &str) -> Rng {
        Rng(seed.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)))
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// 0 to 1
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn pick<'a, T>(&mut self, l: &'a [T]) -> &'a T {
        &l[self.below(l.len())]
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
    pub fn noise(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
}

pub fn samples(s: f32) -> usize {
    (s.max(0.0) * SR) as usize
}
pub fn hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}
pub fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

/// Removes most of the aliasing of a step in a waveform.
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Wave {
    Sine,
    Tri,
    Saw,
    Square,
    Pulse,
}
#[derive(Clone, Copy)]
pub struct Osc {
    pub phase: f32,
}
impl Osc {
    pub fn next(&mut self, w: Wave, f: f32) -> f32 {
        let dt = (f / SR).clamp(0.0, 0.45);
        let p = self.phase;
        self.phase = (p + dt).fract();
        match w {
            Wave::Sine => (p * TAU).sin(),
            Wave::Tri => 1.0 - 4.0 * (p - 0.5).abs(),
            Wave::Saw => 2.0 * p - 1.0 - blep(p, dt),
            Wave::Square | Wave::Pulse => {
                let d = if w == Wave::Square { 0.5 } else { 0.22 };
                let s = if p < d { 1.0 } else { -1.0 };
                s + blep(p, dt) - blep((p + 1.0 - d).fract(), dt)
            }
        }
    }
}

/// State variable filter after Zavalishin. Stable while its frequency moves.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    a: f32,
    b: f32,
}
impl Svf {
    /// Low, band and high
    pub fn next(&mut self, x: f32, f: f32, q: f32) -> (f32, f32, f32) {
        let g = (PI * (f / SR).clamp(0.0002, 0.45)).tan();
        let k = 1.0 / q.max(0.3);
        let h = (x - self.a * (g + k) - self.b) / (1.0 + g * (g + k));
        let bp = g * h + self.a;
        self.a = g * h + bp;
        let lp = g * bp + self.b;
        self.b = g * bp + lp;
        (lp, bp * k, h)
    }
}
pub fn lowpass(b: &mut [f32], f: f32, q: f32) {
    let mut s = Svf::default();
    b.iter_mut().for_each(|x| *x = s.next(*x, f, q).0);
}
pub fn highpass(b: &mut [f32], f: f32, q: f32) {
    let mut s = Svf::default();
    b.iter_mut().for_each(|x| *x = s.next(*x, f, q).2);
}
pub fn bandpass(b: &mut [f32], f: f32, q: f32) {
    let mut s = Svf::default();
    b.iter_mut().for_each(|x| *x = s.next(*x, f, q).1);
}
pub fn sweep(b: &mut [f32], kind: usize, q: f32, f: impl Fn(f32) -> f32) {
    let mut s = Svf::default();
    let n = b.len() as f32;
    b.iter_mut().enumerate().for_each(|(i, x)| {
        let r = s.next(*x, f(i as f32 / n), q);
        *x = [r.0, r.1, r.2][kind];
    });
}

pub fn gen_mono(sec: f32, mut f: impl FnMut(f32, usize) -> f32) -> Mono {
    (0..samples(sec)).map(|i| f(i as f32 / SR, i)).collect()
}
pub fn white(sec: f32, r: &mut Rng) -> Mono {
    (0..samples(sec)).map(|_| r.noise()).collect()
}
/// Falls 3 dB per octave
pub fn pink(sec: f32, r: &mut Rng) -> Mono {
    let mut b = [0f32; 7];
    (0..samples(sec))
        .map(|_| {
            let w = r.noise();
            b[0] = 0.99886 * b[0] + w * 0.0555179;
            b[1] = 0.99332 * b[1] + w * 0.0750759;
            b[2] = 0.969 * b[2] + w * 0.153852;
            b[3] = 0.8665 * b[3] + w * 0.3104856;
            b[4] = 0.55 * b[4] + w * 0.5329522;
            b[5] = -0.7616 * b[5] - w * 0.016898;
            let o = b.iter().sum::<f32>() + w * 0.5362;
            b[6] = w * 0.115926;
            o * 0.11
        })
        .collect()
}
/// Falls 6 dB per octave
pub fn brown(sec: f32, r: &mut Rng) -> Mono {
    let mut a = 0.0;
    (0..samples(sec))
        .map(|_| {
            a = a * 0.996 + r.noise() * 0.06;
            a
        })
        .collect()
}
/// Smooth random movement between 0 and 1
pub fn drift(sec: f32, per_second: f32, r: &mut Rng) -> Mono {
    let step = SR / per_second;
    let k: Vec<f32> = (0..(samples(sec) as f32 / step) as usize + 3).map(|_| r.f()).collect();
    (0..samples(sec))
        .map(|i| {
            let x = i as f32 / step;
            let (a, f) = (x as usize, x.fract());
            let f = f * f * (3.0 - 2.0 * f);
            k[a] + (k[a + 1] - k[a]) * f
        })
        .collect()
}

/// Attack, then exponential decay to nothing at the end
pub fn shape(b: &mut [f32], attack: f32, decay: f32) {
    let n = b.len();
    let tail = samples(0.004).max(1);
    for (i, x) in b.iter_mut().enumerate() {
        let t = i as f32 / SR;
        let e = if t < attack { t / attack } else { (-(t - attack) / decay.max(1e-4)).exp() };
        *x *= e * (((n - i) as f32) / tail as f32).min(1.0);
    }
}
pub fn fades(b: &mut Stereo, a: f32, z: f32) {
    let (n, a, z) = (b.len(), samples(a).max(1), samples(z).max(1));
    for (i, s) in b.iter_mut().enumerate() {
        let g = (i as f32 / a as f32).min((n - i) as f32 / z as f32).min(1.0);
        let g = (g * PI / 2.0).sin();
        *s = [s[0] * g, s[1] * g];
    }
}

pub fn add(to: &mut Stereo, at: usize, m: &[f32], gain: f32, pan: f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
    let (l, r) = (a.cos() * gain * std::f32::consts::SQRT_2, a.sin() * gain * std::f32::consts::SQRT_2);
    if at + m.len() > to.len() && at < to.len() + samples(12.0) {
        to.resize(at + m.len(), [0.0; 2]);
    }
    for (s, x) in to.iter_mut().skip(at).zip(m) {
        s[0] += x * l;
        s[1] += x * r;
    }
}
pub fn mix(to: &mut Stereo, at: usize, from: &Stereo, gain: f32) {
    if at + from.len() > to.len() {
        to.resize(at + from.len(), [0.0; 2]);
    }
    for (s, x) in to[at..].iter_mut().zip(from) {
        s[0] += x[0] * gain;
        s[1] += x[1] * gain;
    }
}
/// Two different mono takes make a wide stereo sound.
pub fn wide(a: Mono, b: Mono) -> Stereo {
    a.into_iter().zip(b).map(|(l, r)| [l, r]).collect()
}
pub fn center(m: Mono) -> Stereo {
    m.into_iter().map(|x| [x, x]).collect()
}
pub fn each(s: &mut Stereo, f: impl Fn(&mut [f32])) {
    for c in 0..2 {
        let mut m: Mono = s.iter().map(|x| x[c]).collect();
        f(&mut m);
        s.iter_mut().zip(m).for_each(|(x, v)| x[c] = v);
    }
}
pub fn drive(s: &mut Stereo, g: f32) {
    let k = 1.0 / g.tanh();
    s.iter_mut().for_each(|x| *x = [(x[0] * g).tanh() * k, (x[1] * g).tanh() * k]);
}

/// Feedback delay network with eight lines. `size` in seconds of decay.
pub fn reverb(s: &Stereo, decay: f32, damp: f32, pre: f32) -> Stereo {
    const L: [usize; 8] = [1423, 1777, 2137, 2503, 2939, 3343, 3821, 4211];
    let scale = (0.6 + decay * 0.18).min(1.6);
    let len: Vec<usize> = L.iter().map(|l| (*l as f32 * scale) as usize).collect();
    let gain: Vec<f32> = len.iter().map(|l| 0.001f32.powf(*l as f32 / SR / decay)).collect();
    let mut line: Vec<Vec<f32>> = len.iter().map(|l| vec![0.0; *l]).collect();
    let mut low = [0f32; 8];
    let mut ap = [vec![0f32; 241], vec![0f32; 331]];
    let mut out = vec![[0.0; 2]; s.len() + samples(decay)];
    let pre = samples(pre);
    let mut hp = [0f32; 2];
    for i in 0..out.len() {
        let mut x = if i >= pre { s.get(i - pre).copied().unwrap_or_default() } else { [0.0; 2] };
        for c in 0..2 {
            let n = ap[c].len();
            let d = ap[c][i % n];
            let v = x[c] + d * 0.6;
            ap[c][i % n] = v;
            x[c] = d - v * 0.6;
        }
        let mut v = [0f32; 8];
        for k in 0..8 {
            let d = line[k][i % len[k]];
            low[k] += (d - low[k]) * (1.0 - damp);
            v[k] = low[k] * gain[k];
        }
        let o = [v[0] - v[2] + v[4] - v[6], v[1] - v[3] + v[5] - v[7]];
        // Householder reflection keeps the energy and mixes all lines.
        let m = v.iter().sum::<f32>() / 4.0;
        for k in 0..8 {
            line[k][i % len[k]] = v[k] - m + x[k % 2] * 0.35;
        }
        for c in 0..2 {
            hp[c] += (o[c] - hp[c]) * 0.02;
            out[i][c] = o[c] - hp[c];
        }
    }
    out
}
pub fn echo(s: &Stereo, time: f32, feedback: f32, repeats: usize) -> Stereo {
    let d = samples(time);
    let mut out = vec![[0.0; 2]; s.len() + d * repeats];
    let mut line = vec![[0f32; 2]; d.max(1)];
    let mut lp = [0f32; 2];
    for i in 0..out.len() {
        let x = s.get(i).copied().unwrap_or_default();
        let e = line[i % d.max(1)];
        for c in 0..2 {
            lp[c] += (e[c] - lp[c]) * 0.35;
        }
        // The sides swap with each repeat.
        line[i % d.max(1)] = [x[0] * 0.9 + lp[1] * feedback, x[1] * 0.4 + lp[0] * feedback];
        out[i] = lp;
    }
    out
}

/// Brings the sound to a level (mean of the louder half, in dB) and holds peaks below -2.5 dB with a look-ahead limiter: Opus can overshoot by more than 1 dB.
pub fn master(s: &mut Stereo, level: f32) {
    let mean = s.iter().fold([0f64; 2], |a, x| [a[0] + x[0] as f64, a[1] + x[1] as f64]).map(|v| (v / s.len().max(1) as f64) as f32);
    s.iter_mut().for_each(|x| *x = [x[0] - mean[0], x[1] - mean[1]]);
    let mut e: Vec<f32> =
        s.chunks(samples(0.1)).map(|c| c.iter().map(|x| x[0] * x[0] + x[1] * x[1]).sum::<f32>() / c.len() as f32 / 2.0).collect();
    e.sort_by(|a, b| b.total_cmp(a));
    let half = &e[..e.len().div_ceil(2)];
    let rms = (half.iter().sum::<f32>() / half.len().max(1) as f32).sqrt().max(1e-6);
    let g = db(level) / rms;
    limit(s, g, db(-2.5));
}
pub fn limit(s: &mut Stereo, gain: f32, top: f32) {
    let look = samples(0.004);
    let need: Vec<f32> = s.iter().map(|x| (top / (x[0].abs().max(x[1].abs()) * gain).max(1e-9)).min(1.0)).collect();
    // Minimum over the window ahead, then smoothed over the same length, never exceeds the target.
    let mut low = need.clone();
    let mut q = std::collections::VecDeque::new();
    for i in (0..need.len()).rev() {
        while q.back().is_some_and(|j: &usize| need[*j] >= need[i]) {
            q.pop_back();
        }
        q.push_back(i);
        while q.front().is_some_and(|j| *j > i + look) {
            q.pop_front();
        }
        low[i] = need[q[0]];
    }
    let mut g = 1f32;
    let release = 1.0 - (-1.0 / (0.12 * SR)).exp();
    let mut held = Vec::with_capacity(low.len());
    for l in &low {
        g = if *l < g { *l } else { g + (l - g) * release };
        held.push(g);
    }
    let mut sum: f64 = look as f64 * held.first().copied().unwrap_or(1.0) as f64;
    for i in 0..s.len() {
        sum += held[i] as f64 - if i >= look { held[i - look] as f64 } else { held[0] as f64 };
        let k = (sum / look as f64) as f32 * gain;
        s[i] = [(s[i][0] * k).clamp(-top, top), (s[i][1] * k).clamp(-top, top)];
    }
}
/// Joins the end to the beginning, so that the sound can repeat.
pub fn looped(mut s: Stereo, fade: f32) -> Stereo {
    let f = samples(fade).min(s.len() / 3);
    let n = s.len() - f;
    for i in 0..f {
        let x = i as f32 / f as f32 * PI / 2.0;
        let (a, b) = (x.sin(), x.cos());
        let t = s[n + i];
        s[i] = [s[i][0] * a + t[0] * b, s[i][1] * a + t[1] * b];
    }
    s.truncate(n);
    s
}
