//! Instruments. Each returns one note, dry and in mono.

use crate::dsp::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Inst {
    Piano,
    Rhodes,
    Guitar,
    Muted,
    Strings,
    Cello,
    Pad,
    Glass,
    Choir,
    Bell,
    Marimba,
    Flute,
    Brass,
    Pluck,
    Lead,
    Square,
    Super,
    Organ,
    Power,
    SubBass,
    PickBass,
    SynthBass,
    Acid,
}
impl Inst {
    pub fn name(self) -> &'static str {
        use Inst::*;
        match self {
            Piano => "piano",
            Rhodes => "electric piano",
            Guitar => "acoustic guitar",
            Muted => "muted guitar",
            Strings => "strings",
            Cello => "cello",
            Pad => "synth pad",
            Glass => "glass pad",
            Choir => "choir pad",
            Bell => "bells",
            Marimba => "marimba",
            Flute => "flute",
            Brass => "brass",
            Pluck => "synth pluck",
            Lead => "synth lead",
            Square => "chip lead",
            Super => "supersaw",
            Organ => "organ",
            Power => "distorted guitar",
            SubBass => "sub bass",
            PickBass => "bass guitar",
            SynthBass => "synth bass",
            Acid => "acid bass",
        }
    }
}

fn adsr(t: f32, d: f32, a: f32, dec: f32, s: f32, r: f32) -> f32 {
    let on = if t < a { t / a } else { s + (1.0 - s) * (-(t - a) / dec).exp() };
    if t < d { on } else { on * (1.0 - (t - d) / r).max(0.0).powi(2) }
}
/// Karplus-Strong string
fn string(f: f32, sec: f32, bright: f32, damp: f32, r: &mut Rng) -> Mono {
    let period = SR / f;
    let n = period as usize;
    let frac = period - n as f32;
    let mut line: Vec<f32> = (0..n + 1).map(|_| r.noise()).collect();
    lowpass(&mut line, 900.0 + bright * 9000.0, 0.6);
    let m = line.iter().sum::<f32>() / line.len() as f32;
    line.iter_mut().for_each(|x| *x -= m);
    let (mut last, mut i) = (0.0, 0);
    let keep = 0.001f32.powf(1.0 / (f * damp.max(0.05)));
    gen_mono(sec, |_, _| {
        let k = line.len();
        let a = line[i % k];
        let b = line[(i + 1) % k];
        let v = a + (b - a) * frac;
        line[i % k] = (v * 0.55 + last * 0.45) * keep;
        last = v;
        i += 1;
        v
    })
}
fn voices(f: f32, sec: f32, n: usize, spread: f32, w: Wave, r: &mut Rng) -> Mono {
    let mut o: Vec<(Osc, f32)> =
        (0..n).map(|i| (Osc { phase: r.f() }, f * 2f32.powf((i as f32 / (n.max(2) - 1) as f32 - 0.5) * spread / 1200.0))).collect();
    let g = 1.0 / (n as f32).sqrt();
    let drift = r.range(4.5, 6.0);
    gen_mono(sec, |t, _| {
        let v = 1.0 + 0.0012 * (t * TAU * drift).sin() * (t * 2.0).min(1.0);
        o.iter_mut().map(|(o, f)| o.next(w, *f * v)).sum::<f32>() * g
    })
}

/// One note. `d` is how long it is held, `v` how hard it is played (0 to 1).
pub fn note(inst: Inst, midi: f32, d: f32, v: f32, r: &mut Rng) -> Mono {
    use Inst::*;
    let f = hz(midi);
    let env = |b: &mut Mono, a: f32, dec: f32, s: f32, rel: f32| {
        b.iter_mut().enumerate().for_each(|(i, x)| *x *= adsr(i as f32 / SR, d, a, dec, s, rel))
    };
    match inst {
        Piano => {
            // Stretched partials that fade faster the higher they are, and a soft hammer
            let sec = (d + 0.35).min(5.0);
            let n = ((9000.0 / f) as usize).clamp(3, 14);
            let p: Vec<(f32, f32, f32, f32)> = (1..=n)
                .map(|k| {
                    let k = k as f32;
                    let stretch = (1.0 + 0.0004 * k * k).sqrt();
                    let level = (0.35 + v * 0.5).powf(k - 1.0) / k.powf(0.7) * if k as usize % 7 == 0 { 0.3 } else { 1.0 };
                    (f * k * stretch, level, 2.6 * (220.0 / f).powf(0.5) / (1.0 + 0.35 * k), r.f())
                })
                .collect();
            let mut out = gen_mono(sec, |t, _| {
                p.iter()
                    .map(|(f, l, d, ph)| ((t * f + ph) * TAU).sin() * l * (-t / d).exp() * (1.0 + 0.15 * (t * TAU * 0.7 * ph).sin()))
                    .sum::<f32>()
                    * 0.4
            });
            let mut h = white(0.03, r);
            lowpass(&mut h, 1200.0 + v * 1500.0, 0.7);
            shape(&mut h, 0.001, 0.007);
            out.iter_mut().zip(h).for_each(|(a, b)| *a += b * 0.25 * v);
            env(&mut out, 0.003, 9.0, 0.9, 0.3);
            out
        }
        Rhodes => {
            let sec = (d + 0.3).min(4.0);
            let mut b = gen_mono(sec, |t, _| {
                let m = (t * f * TAU).sin() * (0.5 + v * 1.2) * (-t / 0.5).exp() + (t * f * 14.0 * TAU).sin() * 0.12 * (-t / 0.05).exp();
                (t * f * TAU + m).sin() * (-t / 1.7).exp() * (1.0 + 0.12 * (t * TAU * 5.0).sin())
            });
            env(&mut b, 0.002, 9.0, 1.0, 0.25);
            b
        }
        Guitar | Muted => {
            let sec = if inst == Muted { 0.4 } else { (d + 0.5).min(4.0) };
            let mut b = string(f, sec, 0.25 + v * 0.45, if inst == Muted { 0.25 } else { 3.0 }, r);
            // Body of the instrument
            let mut body = b.clone();
            bandpass(&mut body, 110.0, 2.0);
            let mut top = b.clone();
            bandpass(&mut top, 2600.0, 0.8);
            for ((x, a), c) in b.iter_mut().zip(body).zip(top) {
                *x = *x * 0.8 + a * 0.7 + c * 0.35;
            }
            env(&mut b, 0.001, 9.0, 1.0, 0.45);
            b
        }
        Strings | Cello => {
            let mut b = voices(f, d + 0.5, if inst == Cello { 3 } else { 7 }, if inst == Cello { 7.0 } else { 16.0 }, Wave::Saw, r);
            let mut noise = white(d + 0.5, r);
            bandpass(&mut noise, 3000.0, 1.0);
            b.iter_mut().zip(noise).for_each(|(x, n)| *x += n * 0.03);
            lowpass(&mut b, (f * 5.0).clamp(700.0, 4200.0) * (0.6 + v * 0.6), 0.7);
            highpass(&mut b, f * 0.7, 0.7);
            env(&mut b, (0.22 - v * 0.14).max(0.05), 2.0, 0.85, 0.5);
            b.iter_mut().for_each(|x| *x *= 0.6);
            b
        }
        Pad | Glass | Choir => {
            let (w, spread, cut, q) = match inst {
                Pad => (Wave::Saw, 22.0, 1100.0, 0.8),
                Glass => (Wave::Tri, 12.0, 5000.0, 0.7),
                _ => (Wave::Saw, 30.0, 2400.0, 0.7),
            };
            let mut b = voices(f, d + 1.4, 5, spread, w, r);
            let ph = r.f();
            let len = d + 1.4;
            sweep(&mut b, 0, q, |x| cut * (0.7 + 0.5 * ((x * len * 0.13 + ph) * TAU).sin().abs() + v * 0.4));
            if inst == Choir {
                // Two vowel resonances
                let (mut a, mut c) = (b.clone(), b.clone());
                bandpass(&mut a, 640.0, 4.0);
                bandpass(&mut c, 1150.0, 5.0);
                b = a.iter().zip(&c).zip(&b).map(|((a, c), b)| a * 0.9 + c * 0.6 + b * 0.12).collect();
            }
            env(&mut b, 0.5_f32.min(d * 0.4), 4.0, 0.9, 1.4);
            b.iter_mut().for_each(|x| *x *= 0.55);
            b
        }
        Bell => {
            let sec = 3.0;
            let p = [(1.0, 1.0, 1.6), (2.0, 0.35, 1.0), (2.76, 0.4, 0.8), (5.4, 0.22, 0.35), (8.93, 0.1, 0.15)];
            gen_mono(sec, |t, _| {
                p.iter().map(|(k, l, d)| (t * f * k * TAU).sin() * l * (-t / d).exp()).sum::<f32>()
                    * 0.5
                    * (t * 900.0).min(1.0)
                    * ((sec - t) * 4.0).min(1.0)
            })
        }
        Marimba => {
            let p = [(1.0, 1.0, 0.35), (3.93, 0.3, 0.1), (9.2, 0.12, 0.03)];
            gen_mono(0.9, |t, _| {
                p.iter().map(|(k, l, d)| (t * f * k * TAU).sin() * l * (-t / d).exp()).sum::<f32>() * 0.8 * (t * 1500.0).min(1.0)
            })
        }
        Flute => {
            let mut o = Osc { phase: 0.0 };
            let mut n = white(d + 0.25, r);
            bandpass(&mut n, f * 2.0, 2.0);
            let mut b = gen_mono(d + 0.25, |t, i| {
                let vib = 1.0 + 0.006 * (t * TAU * 5.1).sin() * ((t - 0.25) * 2.0).clamp(0.0, 1.0);
                let x = o.next(Wave::Sine, f * vib);
                x + 0.18 * (2.0 * x * x - 1.0) + 0.08 * x * x * x + n[i] * 0.18
            });
            env(&mut b, 0.06, 2.0, 0.85, 0.25);
            b.iter_mut().for_each(|x| *x *= 0.6);
            b
        }
        Brass => {
            let mut b = voices(f, d + 0.3, 4, 10.0, Wave::Saw, r);
            sweep(&mut b, 0, 0.8, |x| f * (1.5 + v * 6.0 * (x * 9.0).min(1.0) * (1.0 - x * 0.4)));
            env(&mut b, 0.06, 1.0, 0.8, 0.3);
            b.iter_mut().for_each(|x| *x *= 0.7);
            b
        }
        Pluck => {
            let mut b = voices(f, 0.8, 3, 9.0, Wave::Saw, r);
            sweep(&mut b, 0, 1.4, |x| 300.0 + (1500.0 + v * 5000.0) * (-x * 9.0).exp());
            shape(&mut b, 0.002, 0.22);
            b
        }
        Lead => {
            let mut b = voices(f, d + 0.2, 2, 8.0, Wave::Saw, r);
            lowpass(&mut b, 2600.0 + v * 2500.0, 1.2);
            env(&mut b, 0.012, 0.6, 0.7, 0.2);
            b.iter_mut().for_each(|x| *x *= 0.6);
            b
        }
        Square => {
            let mut o = Osc { phase: 0.0 };
            let mut b = gen_mono(d + 0.03, |_, _| o.next(Wave::Pulse, f) * 0.5);
            env(&mut b, 0.002, 0.3, 0.5, 0.03);
            b
        }
        Super => {
            let mut b = voices(f, d + 0.25, 7, 34.0, Wave::Saw, r);
            lowpass(&mut b, 3000.0 + v * 6000.0, 0.8);
            highpass(&mut b, 180.0, 0.7);
            env(&mut b, 0.01, 1.2, 0.75, 0.25);
            b.iter_mut().for_each(|x| *x *= 0.7);
            b
        }
        Organ => {
            let bars = [(0.5, 0.5), (1.0, 1.0), (1.5, 0.4), (2.0, 0.6), (3.0, 0.3), (4.0, 0.25)];
            let mut b = gen_mono(d + 0.08, |t, _| {
                bars.iter().map(|(k, l)| ((t * f * k + 0.002 * (t * TAU * 6.3).sin()) * TAU).sin() * l).sum::<f32>() * 0.25
            });
            env(&mut b, 0.008, 1.0, 1.0, 0.08);
            b
        }
        Power => {
            // Root, fifth and octave through an amplifier
            let mut b = string(f, d + 0.25, 0.8, 5.0, r);
            for k in [7.02, 12.0] {
                b.iter_mut().zip(string(hz(midi + k), d + 0.25, 0.8, 5.0, r)).for_each(|(a, c)| *a += c * 0.8);
            }
            highpass(&mut b, 90.0, 0.7);
            b.iter_mut().for_each(|x| *x = (*x * 14.0).tanh() * 0.6 + (*x * 4.0).clamp(-0.5, 0.5) * 0.3);
            lowpass(&mut b, 3600.0, 0.9);
            lowpass(&mut b, 5200.0, 0.7);
            env(&mut b, 0.002, 9.0, 1.0, 0.1);
            b.iter_mut().for_each(|x| *x *= 0.6);
            b
        }
        SubBass => {
            let mut b = gen_mono(d + 0.08, |t, _| {
                let x = (t * f * TAU).sin();
                (x * 1.6).tanh() * 0.9
            });
            env(&mut b, 0.006, 3.0, 0.8, 0.08);
            b
        }
        PickBass => {
            let mut b = string(f, d + 0.15, 0.35 + v * 0.2, 2.2, r);
            b.iter_mut()
                .enumerate()
                .for_each(|(i, x)| *x = (*x * 1.6).tanh() * 0.7 + (i as f32 / SR * f * TAU).sin() * 0.45 * (-(i as f32) / SR / 0.9).exp());
            lowpass(&mut b, 1500.0, 0.7);
            env(&mut b, 0.003, 9.0, 1.0, 0.12);
            b
        }
        SynthBass => {
            let mut b = voices(f, d + 0.1, 2, 10.0, Wave::Saw, r);
            let mut s = Osc { phase: 0.0 };
            b.iter_mut().for_each(|x| *x = *x * 0.55 + s.next(Wave::Sine, f) * 0.6);
            sweep(&mut b, 0, 1.3, |x| 180.0 + (500.0 + v * 1200.0) * (-x * 5.0).exp());
            env(&mut b, 0.004, 0.8, 0.7, 0.1);
            b
        }
        Acid => {
            let mut o = Osc { phase: 0.0 };
            let mut b = gen_mono(d + 0.05, |_, _| o.next(Wave::Saw, f) * 0.7);
            sweep(&mut b, 0, 5.0, |x| 200.0 + (300.0 + v * 2600.0) * (-x * 4.0).exp());
            env(&mut b, 0.003, 0.4, 0.6, 0.05);
            b.iter_mut().for_each(|x| *x = (*x * 1.5).tanh() * 0.7);
            b
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Drum {
    Kick,
    Boom,
    Snare,
    Brush,
    Clap,
    Rim,
    Hat,
    Open,
    Ride,
    Crash,
    Shaker,
    Tom,
    Taiko,
    Tick,
}
pub fn drum(d: Drum, v: f32, r: &mut Rng) -> Mono {
    use Drum::*;
    let kick = |sec: f32, from: f32, to: f32, fall: f32, decay: f32| {
        let mut p = 0.0;
        gen_mono(sec, |t, _| {
            p += (to + (from - to) * (-t / fall).exp()) / SR;
            (p * TAU).sin() * (-t / decay).exp() * ((sec - t) * 60.0).min(1.0)
        })
    };
    let metal = |sec: f32, cut: f32, decay: f32, r: &mut Rng| {
        let fs = [2010.0, 2690.0, 3180.0, 4130.0, 5400.0, 7850.0];
        let mut o: Vec<Osc> = fs.iter().map(|_| Osc { phase: r.f() }).collect();
        let mut b = gen_mono(sec, |_, _| o.iter_mut().zip(fs).map(|(o, f)| o.next(Wave::Square, f)).sum::<f32>() * 0.12 + r.noise() * 0.5);
        highpass(&mut b, cut, 0.8);
        shape(&mut b, 0.0005, decay);
        b
    };
    let mut b = match d {
        Kick => {
            let mut b = kick(0.45, 190.0, 48.0, 0.028, 0.14);
            let mut c = white(0.01, r);
            shape(&mut c, 0.0002, 0.002);
            b.iter_mut().zip(c).for_each(|(a, c)| *a += c * 0.35);
            b.iter_mut().for_each(|x| *x = (*x * 1.7).tanh());
            b
        }
        Boom => kick(1.3, 120.0, 38.0, 0.06, 0.45),
        Snare | Brush => {
            let mut n = white(0.28, r);
            highpass(&mut n, if d == Snare { 1500.0 } else { 2600.0 }, 0.7);
            shape(&mut n, if d == Snare { 0.0005 } else { 0.012 }, 0.07);
            let t = kick(0.18, 280.0, 185.0, 0.02, 0.06);
            let k = if d == Snare { 0.7 } else { 0.12 };
            n.iter_mut().enumerate().for_each(|(i, x)| *x = *x * 0.65 + t.get(i).unwrap_or(&0.0) * k);
            n
        }
        Clap => {
            let mut n = white(0.3, r);
            bandpass(&mut n, 1300.0, 1.1);
            n.iter_mut().enumerate().for_each(|(i, x)| {
                let t = i as f32 / SR;
                let e = [0.0, 0.011, 0.023].iter().map(|s| if t >= *s { (-(t - s) / 0.004).exp() } else { 0.0 }).sum::<f32>()
                    + if t > 0.03 { (-(t - 0.03) / 0.07).exp() } else { 0.0 };
                *x *= e * 1.4;
            });
            n
        }
        Rim => {
            let mut b = gen_mono(0.07, |t, _| ((t * 1720.0 * TAU).sin() + (t * 890.0 * TAU).sin() * 0.6) * 0.6);
            shape(&mut b, 0.0003, 0.012);
            b
        }
        Hat => metal(0.09, 7200.0, 0.022, r),
        Open => metal(0.45, 6500.0, 0.14, r),
        Ride => metal(0.9, 5200.0, 0.3, r).iter().map(|x| x * 0.6).collect(),
        Crash => metal(2.4, 3400.0, 0.7, r),
        Shaker => {
            let mut n = white(0.12, r);
            bandpass(&mut n, 6500.0, 0.9);
            shape(&mut n, 0.03, 0.025);
            n
        }
        Tom => kick(0.5, 210.0, 105.0, 0.05, 0.15),
        Taiko => {
            let mut b = kick(1.1, 130.0, 62.0, 0.05, 0.28);
            let mut n = white(0.12, r);
            lowpass(&mut n, 900.0, 0.7);
            shape(&mut n, 0.001, 0.025);
            b.iter_mut().zip(n).for_each(|(a, c)| *a += c * 0.8);
            b.iter_mut().for_each(|x| *x = (*x * 1.6).tanh());
            b
        }
        Tick => {
            let mut b = gen_mono(0.03, |t, _| (t * 3200.0 * TAU).sin());
            shape(&mut b, 0.0002, 0.004);
            b
        }
    };
    b.iter_mut().for_each(|x| *x *= v);
    b
}
