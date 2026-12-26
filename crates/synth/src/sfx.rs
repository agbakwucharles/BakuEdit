//! Sound effects, places and transitions, built from noise, resonances and tones

use crate::{dsp::*, inst};
use std::f32::consts::{PI, TAU};

pub struct Fx {
    pub name: String,
    pub kind: &'static str,
    pub category: &'static str,
    pub tags: Vec<&'static str>,
    pub level: f32,
    pub audio: Box<dyn Fn(&mut Rng) -> Stereo + Send + Sync>,
}

/// Noise that passes by. `peak` is the moment of the loudest point from 0 to 1.
fn whoosh(sec: f32, peak: f32, lo: f32, hi: f32, q: f32, r: &mut Rng) -> Stereo {
    let mut side = |sign: f32| {
        let mut m = pink(sec, r);
        let f = |x: f32| {
            let d = if x < peak { x / peak } else { (1.0 - x) / (1.0 - peak) };
            lo + (hi - lo) * d.max(0.0).powf(1.6)
        };
        sweep(&mut m, 1, q, f);
        let n = m.len() as f32;
        m.iter_mut().enumerate().for_each(|(i, x)| {
            let t = i as f32 / n;
            let d = if t < peak { t / peak } else { (1.0 - t) / (1.0 - peak) };
            *x *= d.max(0.0).powf(2.0) * (1.0 + sign * 0.7 * (t - peak) * 2.0).clamp(0.1, 1.9);
        });
        m
    };
    let (l, rr) = (side(-1.0), side(1.0));
    wide(l, rr)
}
fn riser(sec: f32, from: f32, to: f32, tone: f32, r: &mut Rng) -> Stereo {
    let side = |r: &mut Rng, det: f32| {
        let mut n = white(sec, r);
        sweep(&mut n, 1, 1.5, |x| from * 4.0 * (to * 6.0 / (from * 4.0)).powf(x));
        let mut o = [Osc { phase: r.f() }, Osc { phase: r.f() }];
        let s: Mono = gen_mono(sec, |t, _| {
            let x = t / sec;
            let f = from * (to / from).powf(x * x) * det;
            o[0].next(Wave::Saw, f) + o[1].next(Wave::Saw, f * 1.007)
        });
        n.iter()
            .zip(s)
            .enumerate()
            .map(|(i, (n, s))| {
                let x = i as f32 / SR / sec;
                (n * (1.0 - tone) * 1.6 + s * tone * 0.4) * x.powf(1.8) * (1.0 + 0.25 * (x * x * sec * 40.0).sin())
            })
            .collect::<Mono>()
    };
    let (a, b) = (side(r, 0.997), side(r, 1.003));
    let mut s = wide(a, b);
    fades(&mut s, 0.01, 0.02);
    s
}
fn impact(size: f32, bright: f32, tail: f32, r: &mut Rng) -> Stereo {
    let mut p = 0.0;
    let (top, low) = (150.0 / size, 42.0 / size.sqrt());
    let mut b = gen_mono(0.4 + size, |t, _| {
        p += (low + top * (-t / (0.04 * size)).exp()) / SR;
        (p * TAU).sin() * (-t / (0.28 * size)).exp() * 1.3
    });
    let mut n = white(0.5 * size, r);
    lowpass(&mut n, 500.0 + bright * 7000.0, 0.7);
    shape(&mut n, 0.001, 0.05 * size);
    b.iter_mut().zip(&n).for_each(|(a, c)| *a = (*a * 1.4 + c * (0.5 + bright)).tanh());
    let s = center(b);
    let mut out = s.clone();
    mix(&mut out, 0, &reverb(&s, tail, 0.5 - bright * 0.3, 0.01), 0.5);
    out
}
fn tones(l: &[(f32, f32, f32)], inst: inst::Inst, room: f32, r: &mut Rng) -> Stereo {
    let mut s = vec![[0.0; 2]; samples(0.1)];
    for (at, midi, d) in l {
        let n = inst::note(inst, *midi, *d, 0.7, r);
        add(&mut s, samples(*at), &n, 0.6, 0.0);
    }
    if room > 0.0 {
        let w = reverb(&s, room, 0.4, 0.01);
        mix(&mut s, 0, &w, 0.35);
    }
    s
}
fn click(f: f32, decay: f32, noise: f32, r: &mut Rng) -> Mono {
    let mut b = gen_mono(decay * 8.0 + 0.01, |t, _| (t * f * TAU).sin() + r.noise() * noise);
    shape(&mut b, 0.0004, decay);
    b
}
/// Resonances struck by a short burst, for wood, metal and glass
fn struck(modes: &[(f32, f32, f32)], hard: f32, r: &mut Rng) -> Mono {
    let longest = modes.iter().map(|m| m.2).fold(0.0, f32::max) * 6.0;
    let ph: Vec<f32> = modes.iter().map(|_| r.f() * 0.2).collect();
    let mut b = gen_mono(longest.min(6.0), |t, _| {
        modes.iter().zip(&ph).map(|((f, l, d), p)| ((t * f + p) * TAU).sin() * l * (-t / d).exp()).sum::<f32>()
    });
    let mut n = white(0.02, r);
    lowpass(&mut n, 1000.0 + hard * 9000.0, 0.7);
    shape(&mut n, 0.0003, 0.004);
    b.iter_mut().zip(n).for_each(|(a, c)| *a += c * 0.6);
    shape(&mut b, 0.0005, longest.max(0.05));
    b
}
fn burst(sec: f32, f: f32, q: f32, attack: f32, decay: f32, r: &mut Rng) -> Mono {
    let mut n = white(sec, r);
    bandpass(&mut n, f, q);
    shape(&mut n, attack, decay);
    n
}
fn scatter(sec: f32, count: usize, r: &mut Rng, mut f: impl FnMut(&mut Rng, usize) -> (Mono, f32, f32)) -> Stereo {
    let mut s = vec![[0.0; 2]; samples(sec)];
    for i in 0..count {
        let (m, g, pan) = f(r, i);
        let at = samples(r.f() * (sec - m.len() as f32 / SR).max(0.01));
        add(&mut s, at, &m, g, pan);
    }
    s
}
fn times(m: &mut Stereo, f: impl Fn(f32) -> f32) {
    m.iter_mut().enumerate().for_each(|(i, x)| {
        let g = f(i as f32 / SR);
        *x = [x[0] * g, x[1] * g];
    });
}
fn reversed(mut s: Stereo) -> Stereo {
    s.reverse();
    fades(&mut s, 0.05, 0.01);
    s
}
fn gated(s: &mut Stereo, r: &mut Rng, step: f32, keep: f32) {
    let n = samples(step).max(1);
    for c in s.chunks_mut(n) {
        let on = r.chance(keep);
        let hold = 1 + r.below(24);
        let len = c.len();
        for i in 0..len {
            let e = ((i.min(len - i)) as f32 / 40.0).min(1.0);
            let v = c[i / hold * hold];
            c[i] = if on { [v[0] * e, v[1] * e] } else { [0.0; 2] };
        }
    }
}
fn chirp(f0: f32, f1: f32, sec: f32, wob: f32) -> Mono {
    let mut p = 0.0;
    let mut b = gen_mono(sec, |t, _| {
        let x = t / sec;
        p += (f0 + (f1 - f0) * x + wob * (t * TAU * 32.0).sin()) / SR;
        (p * TAU).sin() * (x * PI).sin()
    });
    shape(&mut b, 0.002, sec * 4.0);
    b
}

// Places

fn rain(sec: f32, heavy: f32, r: &mut Rng) -> Stereo {
    let bed = |r: &mut Rng| {
        let mut n = pink(sec, r);
        highpass(&mut n, 900.0 - heavy * 500.0, 0.7);
        lowpass(&mut n, 7000.0 + heavy * 3000.0, 0.7);
        n.iter_mut().for_each(|x| *x *= 0.4 + heavy);
        n
    };
    let (a, b) = (bed(r), bed(r));
    let mut s = wide(a, b);
    let drops = scatter(sec, (sec * (30.0 + heavy * 90.0)) as usize, r, |r, _| {
        let f = r.range(1400.0, 6500.0);
        (click(f, r.range(0.001, 0.004), 0.7, r), r.range(0.02, 0.16), r.range(-1.0, 1.0))
    });
    mix(&mut s, 0, &drops, 0.8);
    s
}
fn wind(sec: f32, f: f32, gust: f32, r: &mut Rng) -> Stereo {
    let (g, h) = (drift(sec, 0.35 + gust * 0.4, r), drift(sec, 1.3, r));
    let side = |r: &mut Rng, k: f32| {
        let mut n = pink(sec, r);
        let len = n.len() as f32;
        let at = |x: f32| g[((x * len) as usize).min(g.len() - 1)];
        sweep(&mut n, 1, 1.6 + gust, |x| f * k * (0.6 + at(x) * 1.6));
        n.iter_mut().enumerate().for_each(|(i, x)| *x *= 0.25 + (g[i] * 0.8 + h[i] * 0.2).powf(1.0 + gust));
        n
    };
    let (a, b) = (side(r, 1.0), side(r, 1.13));
    wide(a, b)
}
fn waves(sec: f32, period: f32, r: &mut Rng) -> Stereo {
    let mut s = vec![[0.0; 2]; samples(sec)];
    let mut at = -period * 0.5;
    while at < sec {
        let len = period * r.range(1.1, 1.6);
        let w = |r: &mut Rng| {
            let mut n = pink(len, r);
            sweep(&mut n, 0, 0.7, |x| 300.0 + 5200.0 * (x * PI).sin().powi(3));
            let k = n.len() as f32;
            n.iter_mut().enumerate().for_each(|(i, x)| {
                let t = i as f32 / k;
                *x *= if t < 0.35 { (t / 0.35).powi(2) } else { ((1.0 - t) / 0.65).powf(1.6) };
            });
            n
        };
        let one = wide(w(r), w(r));
        let skip = samples(-at);
        let g = r.range(0.7, 1.1);
        for (i, x) in one.iter().enumerate().skip(skip) {
            let j = i + samples(at.max(0.0)) - skip;
            if let Some(o) = s.get_mut(j) {
                *o = [o[0] + x[0] * g, o[1] + x[1] * g];
            }
        }
        at += period * r.range(0.75, 1.2);
    }
    let low = wide(brown(sec, r), brown(sec, r));
    mix(&mut s, 0, &low, 0.25);
    s
}
fn stream(sec: f32, big: f32, r: &mut Rng) -> Stereo {
    let bed = |r: &mut Rng| {
        let mut n = pink(sec, r);
        bandpass(&mut n, 700.0 - big * 350.0, 0.5);
        n.iter_mut().for_each(|x| *x *= 0.5 + big);
        n
    };
    let (a, b) = (bed(r), bed(r));
    let mut s = wide(a, b);
    let bubbles = scatter(sec, (sec * 55.0) as usize, r, |r, _| {
        let f = r.range(350.0, 1700.0) / (1.0 + big);
        (chirp(f, f * r.range(1.1, 1.7), r.range(0.02, 0.07), 0.0), r.range(0.03, 0.14), r.range(-0.9, 0.9))
    });
    mix(&mut s, 0, &bubbles, 1.0);
    s
}
fn birds(sec: f32, count: usize, r: &mut Rng) -> Stereo {
    let kinds: Vec<(f32, usize, f32, f32)> =
        (0..4).map(|_| (r.range(2300.0, 5200.0), 2 + r.below(5), r.range(0.05, 0.13), r.range(-900.0, 1300.0))).collect();
    let mut s = scatter(sec, count, r, |r, i| {
        let (f, n, d, up) = kinds[i % 4];
        let mut m = vec![0.0; samples(n as f32 * d * 1.5 + 0.05)];
        for k in 0..n {
            let c = chirp(f * r.range(0.95, 1.05), f + up * r.range(0.6, 1.1), d, if i % 3 == 0 { 250.0 } else { 0.0 });
            m[samples(k as f32 * d * 1.4)..].iter_mut().zip(c).for_each(|(a, b)| *a += b);
        }
        (m, r.range(0.04, 0.2), r.range(-0.9, 0.9))
    });
    let w = reverb(&s, 1.8, 0.4, 0.03);
    mix(&mut s, 0, &w, 0.6);
    s
}
fn crickets(sec: f32, r: &mut Rng) -> Stereo {
    let mut s = vec![[0.0; 2]; samples(sec)];
    for _ in 0..6 {
        let (f, rate, ph, g, pan) = (r.range(3800.0, 5200.0), r.range(1.4, 2.6), r.f(), r.range(0.02, 0.09), r.range(-1.0, 1.0));
        let m = gen_mono(sec, |t, _| {
            let c = (t * rate + ph).fract();
            let on = if c < 0.45 { (c / 0.45 * PI).sin() } else { 0.0 };
            (t * f * TAU).sin() * on * (0.5 + 0.5 * (t * 38.0 * TAU).sin()).powi(2)
        });
        add(&mut s, 0, &m, g, pan);
    }
    s
}
fn thunder(sec: f32, near: f32, r: &mut Rng) -> Stereo {
    let side = |r: &mut Rng| {
        let mut n = brown(sec, r);
        sweep(&mut n, 0, 0.7, |x| 90.0 + near * 1600.0 * (-x * 7.0).exp() + 160.0 * (1.0 - x));
        let d = drift(sec, 5.0, r);
        n.iter_mut().enumerate().for_each(|(i, x)| {
            let t = i as f32 / SR;
            *x *= (t * (3.0 + near * 60.0)).min(1.0) * (-t / (sec * 0.32)).exp() * (0.25 + d[i] * 1.2);
        });
        n
    };
    let (a, b) = (side(r), side(r));
    let mut s = wide(a, b);
    if near > 0.5 {
        let c = burst(0.5, 1700.0, 0.6, 0.002, 0.08, r);
        add(&mut s, 0, &c, 0.25, 0.0);
    }
    fades(&mut s, 0.002, 0.5);
    s
}
/// Many voices, without words: noise through moving vowel resonances
fn murmur(sec: f32, voices: usize, r: &mut Rng) -> Stereo {
    let mut s = vec![[0.0; 2]; samples(sec)];
    for _ in 0..voices {
        let f0 = r.range(95.0, 230.0);
        let (syll, vowel) = (drift(sec, r.range(4.0, 6.5), r), drift(sec, 3.0, r));
        let talk = drift(sec, 0.4, r);
        let mut o = Osc { phase: r.f() };
        let mut m = gen_mono(sec, |_, i| o.next(Wave::Pulse, f0 * (0.9 + 0.25 * talk[i])) * 0.5 + r.noise() * 0.08);
        let len = m.len() as f32;
        sweep(&mut m, 1, 3.5, |x| 350.0 + 900.0 * vowel[((x * len) as usize).min(vowel.len() - 1)]);
        lowpass(&mut m, 2600.0, 0.7);
        m.iter_mut().enumerate().for_each(|(i, x)| *x *= (syll[i] * 1.6 - 0.45).max(0.0) * ((talk[i] - 0.35) * 5.0).clamp(0.0, 1.0));
        add(&mut s, 0, &m, r.range(0.1, 0.3), r.range(-0.9, 0.9));
    }
    let mut w = reverb(&s, 1.1, 0.5, 0.01);
    w.truncate(samples(sec));
    s.iter_mut().zip(w).for_each(|(a, b)| *a = [a[0] * 0.5 + b[0] * 0.9, a[1] * 0.5 + b[1] * 0.9]);
    s
}
fn fire(sec: f32, r: &mut Rng) -> Stereo {
    let d = drift(sec, 2.5, r);
    let bed = |r: &mut Rng| {
        let mut n = brown(sec, r);
        bandpass(&mut n, 220.0, 0.4);
        n.iter_mut().enumerate().for_each(|(i, x)| *x *= 0.5 + d[i] * 0.8);
        n
    };
    let (a, b) = (bed(r), bed(r));
    let mut s = wide(a, b);
    let c = scatter(sec, (sec * 13.0) as usize, r, |r, _| {
        let loud = r.f().powi(4);
        (click(r.range(900.0, 4200.0), r.range(0.001, 0.006), 1.5, r), 0.06 + loud * 0.7, r.range(-0.7, 0.7))
    });
    mix(&mut s, 0, &c, 1.0);
    s
}
fn city(sec: f32, r: &mut Rng) -> Stereo {
    let bed = |r: &mut Rng| {
        let mut n = brown(sec, r);
        lowpass(&mut n, 420.0, 0.7);
        n
    };
    let (a, b) = (bed(r), bed(r));
    let mut s = wide(a, b);
    for _ in 0..(sec / 4.0) as usize {
        let len = r.range(4.0, 8.0);
        let w = whoosh(len, r.range(0.35, 0.65), 140.0, r.range(500.0, 1100.0), 0.6, r);
        let at = samples(r.f() * (sec - len).max(0.1));
        mix(&mut s, at, &w, r.range(0.4, 1.1));
    }
    let horns = scatter(sec, (sec / 14.0) as usize + 1, r, |r, _| {
        let (f, d) = (r.range(330.0, 480.0), r.range(0.15, 0.5));
        let mut o = [Osc { phase: 0.0 }, Osc { phase: 0.3 }];
        let mut m = gen_mono(d, |_, _| o[0].next(Wave::Saw, f) + o[1].next(Wave::Saw, f * 1.26));
        lowpass(&mut m, 1300.0, 0.8);
        shape(&mut m, 0.02, 9.0);
        (m, r.range(0.015, 0.04), r.range(-0.9, 0.9))
    });
    mix(&mut s, 0, &reverb(&horns, 2.4, 0.5, 0.05), 1.0);
    s.truncate(samples(sec));
    s
}
fn key_press(r: &mut Rng, f: f32) -> Mono {
    let mut a = click(f * r.range(0.9, 1.15), 0.005, 0.9, r);
    let b = click(f * 0.35, 0.012, 0.3, r);
    a.resize(a.len().max(b.len()), 0.0);
    a.iter_mut().zip(b).for_each(|(x, y)| *x = *x * 0.6 + y * 0.7);
    a
}
fn room(sec: f32, f: f32, hum: f32, r: &mut Rng) -> Stereo {
    let bed = |r: &mut Rng| {
        let mut n = pink(sec, r);
        lowpass(&mut n, f, 0.6);
        n
    };
    let (a, b) = (bed(r), bed(r));
    let mut s = wide(a, b);
    let h = gen_mono(sec, |t, _| [(100.0, 0.5), (200.0, 0.3), (300.0, 0.15)].iter().map(|(f, l)| (t * f * TAU).sin() * l).sum());
    add(&mut s, 0, &h, hum, 0.0);
    s
}
fn steps(ground: usize, count: usize, gap: f32, r: &mut Rng) -> Stereo {
    let mut s = vec![[0.0; 2]; samples(count as f32 * gap + 0.4)];
    for i in 0..count {
        let v = r.range(0.75, 1.0);
        for (dt, k) in [(0.0, 1.0), (r.range(0.07, 0.1), 0.45)] {
            let m = match ground {
                0 => struck(&[(110.0, 0.9, 0.03), (240.0, 0.5, 0.02), (620.0, 0.2, 0.01)], 0.35, r),
                1 => burst(0.16, 2600.0, 0.5, 0.008, 0.035, r).iter().map(|x| x * 1.6).collect(),
                2 => {
                    let mut g = vec![0.0; samples(0.16)];
                    for _ in 0..26 {
                        let c = click(r.range(1500.0, 5200.0), 0.002, 1.2, r);
                        let at = samples(r.f() * 0.1);
                        g[at..].iter_mut().zip(c).for_each(|(a, b)| *a += b * 0.3);
                    }
                    g
                }
                _ => burst(0.2, 900.0, 0.7, 0.02, 0.05, r).iter().map(|x| x * 1.8).collect(),
            };
            add(&mut s, samples(i as f32 * gap + dt + r.range(0.0, 0.015)), &m, v * k * 0.7, if i % 2 == 0 { -0.15 } else { 0.15 });
        }
    }
    s
}
fn claps(sec: f32, people: usize, r: &mut Rng) -> Stereo {
    let mut s = vec![[0.0; 2]; samples(sec)];
    for _ in 0..people {
        let (f, gap, pan, g) = (r.range(900.0, 2100.0), r.range(0.2, 0.32), r.range(-1.0, 1.0), r.range(0.05, 0.2));
        let mut t = r.f() * 0.5;
        let stop = sec * r.range(0.7, 0.98);
        while t < stop {
            let m = burst(0.06, f * r.range(0.9, 1.1), 1.2, 0.0005, 0.009, r);
            let fade = (t * 3.0).min(1.0) * ((stop - t) / (sec * 0.35)).min(1.0);
            add(&mut s, samples(t), &m, g * fade, pan);
            t += gap * r.range(0.85, 1.15);
        }
    }
    let w = reverb(&s, 1.2, 0.4, 0.015);
    mix(&mut s, 0, &w, 0.5);
    s
}

pub fn all() -> Vec<Fx> {
    let mut l: Vec<Fx> = vec![];
    let mut push = |names: &[&str],
                    kind: &'static str,
                    category: &'static str,
                    tags: &[&'static str],
                    level: f32,
                    f: fn(usize, &mut Rng) -> Stereo| {
        for (k, n) in names.iter().enumerate() {
            l.push(Fx { name: n.to_string(), kind, category, tags: tags.to_vec(), level, audio: Box::new(move |r| f(k, r)) });
        }
    };
    let s = "sfx";
    // Cinematic, 34
    push(
        &["Deep Impact", "Colossal Impact", "Tight Impact", "Metal-edged Impact", "Distant Impact", "Bunker Impact"],
        s,
        "Cinematic",
        &["impact", "hit", "trailer"],
        -16.0,
        |k, r| impact([1.0, 1.8, 0.6, 0.9, 1.4, 1.2][k], [0.3, 0.45, 0.6, 1.0, 0.05, 0.2][k], [1.8, 4.0, 0.8, 2.2, 5.0, 2.8][k], r),
    );
    push(
        &["Short Riser", "Long Riser", "Noise Riser", "Tonal Riser", "Trembling Riser", "Dark Riser"],
        s,
        "Cinematic",
        &["riser", "build-up", "tension"],
        -17.0,
        |k, r| {
            riser(
                [2.0, 6.0, 3.0, 4.0, 3.5, 5.0][k],
                [110.0, 55.0, 90.0, 220.0, 130.0, 41.0][k],
                [880.0, 880.0, 1400.0, 1760.0, 700.0, 330.0][k],
                [0.5, 0.45, 0.05, 0.85, 0.6, 0.7][k],
                r,
            )
        },
    );
    push(
        &["Dramatic Hit", "Orchestral Stab Hit", "Dark Piano Hit", "Courtroom Hit", "Revelation Hit", "Final Hit"],
        s,
        "Cinematic",
        &["hit", "dramatic", "stinger"],
        -16.0,
        |k, r| {
            let root = [36.0, 41.0, 33.0, 38.0, 43.0, 31.0][k];
            let i = [inst::Inst::Brass, inst::Inst::Strings, inst::Inst::Piano, inst::Inst::Cello, inst::Inst::Choir, inst::Inst::Brass][k];
            let mut s = tones(
                &[
                    (0.0, root, 1.2),
                    (0.0, root + 12.0, 1.2),
                    (0.0, root + 15.0, 1.2),
                    (0.0, root + 19.0, 1.2),
                    (0.0, root + 24.0 + (k % 2) as f32, 1.0),
                ],
                i,
                3.0,
                r,
            );
            mix(&mut s, 0, &impact(0.9 + k as f32 * 0.1, 0.4, 2.0, r), 0.7);
            s
        },
    );
    push(
        &["Low Sweep", "Bright Sweep", "Metallic Sweep", "Slow Dark Sweep", "Airy Sweep"],
        s,
        "Cinematic",
        &["sweep", "movement"],
        -18.0,
        |k, r| {
            whoosh(
                [1.6, 1.0, 1.3, 3.2, 2.0][k],
                [0.7, 0.6, 0.8, 0.75, 0.5][k],
                [70.0, 600.0, 900.0, 50.0, 2000.0][k],
                [900.0, 7000.0, 4200.0, 500.0, 9000.0][k],
                [0.8, 0.8, 7.0, 0.9, 0.6][k],
                r,
            )
        },
    );
    push(
        &["Sub Boom", "Rolling Boom", "Falling Boom", "Canyon Boom", "Muffled Boom"],
        s,
        "Cinematic",
        &["boom", "low", "bass"],
        -15.0,
        |k, _r| {
            let mut p = 0.0;
            let (a, z, d) = ([90.0, 70.0, 160.0, 80.0, 60.0][k], [34.0, 30.0, 24.0, 40.0, 38.0][k], [0.7, 1.4, 1.1, 0.8, 0.5][k]);
            let m = gen_mono(d * 3.5, |t, _| {
                p += (z + (a - z) * (-t / (d * 0.25)).exp()) / SR;
                ((p * TAU).sin() * 2.0).tanh()
                    * (-t / d).exp()
                    * (t * 300.0).min(1.0)
                    * if k == 1 { 0.7 + 0.3 * (t * 11.0 * TAU).sin() } else { 1.0 }
            });
            let mut s = center(m);
            if k == 3 {
                let e = echo(&s, 0.45, 0.55, 4);
                mix(&mut s, 0, &e, 0.7);
            }
            let n = [0.25, 0.4, 0.2, 0.6, 0.1][k];
            let w = reverb(&s, 2.5, 0.6, 0.02);
            mix(&mut s, 0, &w, n);
            fades(&mut s, 0.001, 0.3);
            s
        },
    );
    push(
        &["Tension Drone", "Nervous Strings", "Heartbeat Tension", "Ticking Tension", "Scraping Tension", "Rising Dread"],
        s,
        "Cinematic",
        &["tension", "suspense", "horror"],
        -20.0,
        |k, r| match k {
            0 => {
                let mut s = vec![[0.0; 2]; samples(6.0)];
                for (i, m) in [33.0, 33.12, 40.0, 45.9, 46.1].iter().enumerate() {
                    add(&mut s, 0, &inst::note(inst::Inst::Pad, *m, 5.0, 0.4, r), 0.4, i as f32 * 0.4 - 0.8);
                }
                fades(&mut s, 1.5, 1.5);
                s
            }
            1 => {
                let l: Vec<(f32, f32, f32)> = (0..42).map(|i| (i as f32 * 0.095, 76.0 + (i % 2) as f32, 0.08)).collect();
                let mut s = tones(&l, inst::Inst::Strings, 1.5, r);
                times(&mut s, |t| (t / 4.0).min(1.0).powf(1.3));
                s
            }
            2 => {
                let mut s = vec![[0.0; 2]; samples(6.0)];
                for i in 0..7 {
                    for (d, v) in [(0.0, 1.0), (0.26, 0.7)] {
                        let mut m = click(52.0, 0.06, 0.02, r);
                        lowpass(&mut m, 160.0, 0.7);
                        add(&mut s, samples(i as f32 * 0.82 + d), &m, v * 1.5, 0.0);
                    }
                }
                s
            }
            3 => {
                let mut s = vec![[0.0; 2]; samples(6.0)];
                for i in 0..12 {
                    add(
                        &mut s,
                        samples(i as f32 * 0.5),
                        &struck(&[(2400.0 + (i % 2) as f32 * 500.0, 0.7, 0.012), (4100.0, 0.3, 0.007)], 0.9, r),
                        0.5,
                        0.0,
                    );
                }
                let w = reverb(&s, 3.0, 0.3, 0.02);
                mix(&mut s, 0, &w, 0.7);
                s
            }
            4 => {
                let d = drift(4.0, 7.0, r);
                let mut m = white(4.0, r);
                sweep(&mut m, 1, 18.0, |x| 700.0 + 1800.0 * d[(x * (d.len() - 1) as f32) as usize]);
                let s = center(m);
                let mut o = reverb(&s, 3.0, 0.3, 0.0);
                fades(&mut o, 0.6, 1.0);
                o
            }
            _ => {
                let mut s = riser(5.0, 46.0, 98.0, 0.9, r);
                let w = reverb(&s, 2.0, 0.6, 0.0);
                mix(&mut s, 0, &w, 0.6);
                s
            }
        },
    );
    // Interface, 32
    push(
        &["Soft Click", "Sharp Click", "Mouse Click", "Wooden Click", "Tiny Click", "Double Click", "Muted Click"],
        s,
        "Interface",
        &["click", "ui", "button"],
        -20.0,
        |k, r| {
            let mut s = vec![[0.0; 2]; samples(0.02)];
            let (f, d, n) = [
                (900.0, 0.006, 0.1),
                (3200.0, 0.002, 0.6),
                (2300.0, 0.0025, 1.0),
                (620.0, 0.012, 0.15),
                (5200.0, 0.0012, 0.2),
                (2300.0, 0.0025, 1.0),
                (380.0, 0.012, 0.1),
            ][k];
            add(&mut s, 0, &click(f, d, n, r), 0.7, 0.0);
            if k == 2 || k == 5 {
                add(&mut s, samples(0.07), &click(f * 1.2, d, n, r), 0.4, 0.0);
            }
            if k == 5 {
                add(&mut s, samples(0.16), &click(f, d, n, r), 0.7, 0.0);
                add(&mut s, samples(0.22), &click(f * 1.2, d, n, r), 0.4, 0.0);
            }
            s
        },
    );
    push(
        &[
            "Gentle Notification",
            "Bright Notification",
            "Two-tone Notification",
            "Marimba Notification",
            "Glass Notification",
            "Message Received",
            "Task Finished",
        ],
        s,
        "Interface",
        &["notification", "ui", "alert"],
        -20.0,
        |k, r| {
            use inst::Inst::*;
            let (i, l): (_, &[(f32, f32, f32)]) = [
                (Bell, &[(0.0, 79.0, 0.4), (0.12, 84.0, 0.6)][..]),
                (Bell, &[(0.0, 88.0, 0.3), (0.08, 91.0, 0.3), (0.16, 96.0, 0.6)]),
                (Rhodes, &[(0.0, 76.0, 0.2), (0.18, 71.0, 0.5)]),
                (Marimba, &[(0.0, 72.0, 0.2), (0.1, 76.0, 0.2), (0.2, 79.0, 0.4)]),
                (Glass, &[(0.0, 84.0, 0.2), (0.15, 91.0, 0.3)]),
                (Pluck, &[(0.0, 81.0, 0.1), (0.09, 86.0, 0.2)]),
                (Marimba, &[(0.0, 67.0, 0.2), (0.09, 71.0, 0.2), (0.18, 74.0, 0.2), (0.27, 79.0, 0.5)]),
            ][k];
            tones(l, i, 1.0, r)
        },
    );
    push(
        &["Bubble Pop", "Cork Pop", "Soft Pop", "High Pop", "Double Pop", "Mouth Pop"],
        s,
        "Interface",
        &["pop", "ui", "cute"],
        -18.0,
        |k, r| {
            let one = |a: f32, z: f32, d: f32| {
                let mut p = 0.0;
                let mut m = gen_mono(d * 6.0, |t, _| {
                    p += (z + (a - z) * (-t / (d * 0.7)).exp()) / SR;
                    (p * TAU).sin()
                });
                shape(&mut m, 0.001, d);
                m
            };
            let mut s = vec![[0.0; 2]; samples(0.05)];
            let (a, z, d) = [
                (300.0, 1300.0, 0.03),
                (900.0, 260.0, 0.03),
                (240.0, 520.0, 0.04),
                (900.0, 2600.0, 0.018),
                (400.0, 1500.0, 0.022),
                (1500.0, 420.0, 0.022),
            ][k];
            add(&mut s, 0, &one(a, z, d), 0.8, 0.0);
            if k == 1 {
                add(&mut s, 0, &burst(0.05, 1800.0, 0.7, 0.0005, 0.006, r), 0.7, 0.0);
            }
            if k == 4 {
                add(&mut s, samples(0.11), &one(a * 1.3, z * 1.3, d), 0.8, 0.0);
            }
            s
        },
    );
    push(
        &["Button Press", "Button Release", "Toggle On", "Toggle Off", "Heavy Switch", "Arcade Button"],
        s,
        "Interface",
        &["button", "switch", "ui"],
        -19.0,
        |k, r| {
            let mut s = vec![[0.0; 2]; samples(0.05)];
            match k {
                0 | 1 => add(
                    &mut s,
                    0,
                    &struck(&[(420.0 + k as f32 * 260.0, 0.8, 0.012), (1300.0 + k as f32 * 500.0, 0.4, 0.006)], 0.6, r),
                    0.7,
                    0.0,
                ),
                2 | 3 => {
                    let (a, b) = if k == 2 { (660.0, 990.0) } else { (990.0, 660.0) };
                    add(&mut s, 0, &click(a, 0.02, 0.05, r), 0.6, 0.0);
                    add(&mut s, samples(0.06), &click(b, 0.03, 0.03, r), 0.6, 0.0);
                }
                4 => {
                    add(&mut s, 0, &struck(&[(160.0, 1.0, 0.03), (780.0, 0.5, 0.015), (2600.0, 0.4, 0.01)], 0.9, r), 0.9, 0.0);
                    add(&mut s, samples(0.045), &struck(&[(240.0, 0.8, 0.02), (1900.0, 0.4, 0.01)], 0.9, r), 0.5, 0.0);
                }
                _ => {
                    add(&mut s, 0, &struck(&[(300.0, 0.8, 0.02), (900.0, 0.5, 0.01)], 0.8, r), 0.7, 0.0);
                    add(&mut s, samples(0.03), &inst::note(inst::Inst::Square, 84.0, 0.05, 0.6, r), 0.35, 0.0);
                }
            }
            s
        },
    );
    push(
        &["Digital Alert", "Urgent Alert", "Error Buzz", "Low Battery Alert", "Scanner Beep", "Access Granted"],
        s,
        "Interface",
        &["alert", "digital", "beep"],
        -20.0,
        |k, r| {
            use inst::Inst::*;
            let (i, l): (_, Vec<(f32, f32, f32)>) = match k {
                0 => (Square, vec![(0.0, 86.0, 0.08), (0.14, 86.0, 0.08)]),
                1 => (Square, (0..6).map(|i| (i as f32 * 0.11, if i % 2 == 0 { 88.0 } else { 83.0 }, 0.09)).collect()),
                2 => (Lead, vec![(0.0, 40.0, 0.14), (0.2, 40.0, 0.28)]),
                3 => (Square, vec![(0.0, 76.0, 0.12), (0.18, 72.0, 0.12), (0.36, 67.0, 0.25)]),
                4 => (Flute, vec![(0.0, 96.0, 0.09)]),
                _ => (Square, vec![(0.0, 79.0, 0.07), (0.09, 84.0, 0.07), (0.18, 91.0, 0.2)]),
            };
            tones(&l, i, 0.4, r)
        },
    );
    // Technology, 32
    push(
        &["Short Glitch", "Stutter Glitch", "Data Glitch", "Broken Signal", "Bit Crush Glitch", "Tape Stop Glitch", "Glitch Burst"],
        s,
        "Technology",
        &["glitch", "digital", "error"],
        -19.0,
        |k, r| {
            let sec = [0.35, 0.8, 1.1, 1.6, 0.6, 0.9, 0.45][k];
            let mut f = 200.0;
            let mut o = Osc { phase: 0.0 };
            let mut m = gen_mono(sec, |t, i| {
                if i % [900, 2400, 700, 3300, 1200, 48000, 500][k] == 0 {
                    f = 80.0 * 2f32.powf(r.f() * 6.0);
                }
                let g = if k == 5 { 440.0 * (1.0 - t / sec).powf(1.5) + 20.0 } else { f };
                o.next(if k % 2 == 0 { Wave::Square } else { Wave::Saw }, g) * 0.5 + r.noise() * [0.3, 0.1, 0.2, 0.6, 0.1, 0.02, 0.5][k]
            });
            highpass(&mut m, 120.0, 0.7);
            let mut s = center(m);
            if k != 5 {
                gated(&mut s, r, [0.02, 0.05, 0.03, 0.06, 0.04, 1.0, 0.015][k], [0.7, 0.6, 0.6, 0.5, 0.8, 1.0, 0.75][k]);
            }
            s
        },
    );
    push(
        &["Electronic Pulse", "Fast Pulse", "Deep Pulse", "Charging Pulse", "Sonar Pulse"],
        s,
        "Technology",
        &["pulse", "electronic"],
        -19.0,
        |k, r| {
            let (n, gap, f, d) =
                [(4, 0.4, 220.0, 0.12), (10, 0.12, 440.0, 0.04), (3, 0.7, 65.0, 0.3), (12, 0.14, 160.0, 0.05), (2, 1.4, 1180.0, 0.35)][k];
            let mut s = vec![[0.0; 2]; samples(n as f32 * gap + 0.2)];
            for i in 0..n {
                let f = if k == 3 { f * 2f32.powf(i as f32 / 5.0) } else { f };
                add(&mut s, samples(i as f32 * gap), &click(f, d, 0.01, r), 0.7, 0.0);
            }
            let w = reverb(&s, if k == 4 { 4.0 } else { 0.8 }, 0.3, 0.0);
            mix(&mut s, 0, &w, if k == 4 { 0.9 } else { 0.25 });
            s
        },
    );
    push(
        &["Servo Move", "Gear Turn", "Ratchet", "Hydraulic Release", "Printer Feed", "Robot Arm", "Locking Bolt"],
        s,
        "Technology",
        &["mechanical", "machine"],
        -19.0,
        |k, r| match k {
            0 | 5 => {
                let sec = if k == 0 { 0.7 } else { 1.5 };
                let mut o = Osc { phase: 0.0 };
                let d = drift(sec, 4.0, r);
                let mut m = gen_mono(sec, |t, i| {
                    o.next(Wave::Saw, 240.0 + 500.0 * (t / sec * PI).sin() + if k == 5 { d[i] * 400.0 } else { 0.0 }) * 0.5
                        + r.noise() * 0.12
                });
                bandpass(&mut m, 1500.0, 0.8);
                let mut s = center(m);
                fades(&mut s, 0.03, 0.05);
                add(&mut s, samples(sec - 0.05), &struck(&[(300.0, 0.7, 0.02), (1500.0, 0.3, 0.01)], 0.7, r), 0.4, 0.0);
                s
            }
            1 | 2 | 4 => {
                let (n, gap) = [(0, 0.0), (9, 0.085), (14, 0.042), (0, 0.0), (24, 0.05)][k];
                let mut s = vec![[0.0; 2]; samples(n as f32 * gap + 0.1)];
                for i in 0..n {
                    let m = struck(&[(700.0 + k as f32 * 250.0, 0.6, 0.008), (2300.0, 0.4, 0.006), (4700.0, 0.2, 0.003)], 1.0, r);
                    add(&mut s, samples(i as f32 * gap + r.range(0.0, 0.006)), &m, 0.6 + 0.2 * (i % 2) as f32, 0.0);
                }
                if k == 4 {
                    let n = burst(1.2, 1200.0, 0.8, 0.05, 2.0, r);
                    add(&mut s, 0, &n, 0.25, 0.0);
                }
                s
            }
            3 => {
                let mut s = center(burst(1.4, 4200.0, 0.5, 0.01, 0.4, r));
                add(&mut s, 0, &struck(&[(140.0, 1.0, 0.05), (900.0, 0.3, 0.02)], 0.8, r), 0.7, 0.0);
                s
            }
            _ => {
                let mut s = center(struck(&[(180.0, 1.0, 0.04), (730.0, 0.6, 0.05), (2100.0, 0.4, 0.03), (3900.0, 0.2, 0.02)], 1.0, r));
                add(&mut s, samples(0.13), &struck(&[(140.0, 1.0, 0.06), (520.0, 0.6, 0.06), (1700.0, 0.3, 0.03)], 1.0, r), 1.0, 0.0);
                let w = reverb(&s, 0.9, 0.4, 0.0);
                mix(&mut s, 0, &w, 0.4);
                s
            }
        },
    );
    push(
        &["Computer Processing", "Data Stream", "Boot Sequence", "Hard Drive Seek", "Keyboard Terminal", "System Shutdown"],
        s,
        "Technology",
        &["computer", "data"],
        -20.0,
        |k, r| {
            use inst::Inst::*;
            match k {
                0 | 1 | 4 => {
                    let (n, gap) = [(26, 0.06), (60, 0.025), (0, 0.0), (0, 0.0), (18, 0.09)][k];
                    let l: Vec<(f32, f32, f32)> =
                        (0..n).map(|i| (i as f32 * gap, 72.0 + r.below(5) as f32 * if k == 1 { 5.0 } else { 3.0 }, gap * 0.6)).collect();
                    tones(&l, Square, 0.0, r)
                }
                2 => tones(&[(0.0, 48.0, 0.5), (0.25, 60.0, 0.4), (0.5, 67.0, 0.4), (0.75, 72.0, 0.4), (1.0, 79.0, 1.2)], Glass, 1.5, r),
                3 => {
                    let mut s = vec![[0.0; 2]; samples(1.8)];
                    let mut t = 0.0;
                    while t < 1.6 {
                        add(&mut s, samples(t), &click(r.range(700.0, 1400.0), 0.004, 0.8, r), 0.5, 0.0);
                        t += r.range(0.02, 0.13);
                    }
                    s
                }
                _ => {
                    let mut s = tones(&[(0.0, 79.0, 0.3), (0.2, 72.0, 0.3), (0.4, 67.0, 0.3), (0.6, 55.0, 0.8)], Glass, 1.2, r);
                    fades(&mut s, 0.01, 0.6);
                    s
                }
            }
        },
    );
    push(
        &["Force Field", "Energy Charge", "Laser Shot", "Teleport", "Hover Engine", "Alien Signal", "Plasma Discharge"],
        s,
        "Technology",
        &["sci-fi", "space", "energy"],
        -18.0,
        |k, r| {
            let sec = [2.4, 1.8, 0.4, 1.4, 3.0, 2.2, 0.9][k];
            let mut p = 0.0;
            let mut m = gen_mono(sec, |t, _| {
                let x = t / sec;
                let f = match k {
                    0 => 90.0 + 8.0 * (t * 6.0 * TAU).sin(),
                    1 => 80.0 * 12f32.powf(x),
                    2 => 2600.0 * (-x * 5.0).exp() + 90.0,
                    3 => 400.0 + 1800.0 * x + 300.0 * (t * 40.0 * TAU).sin(),
                    4 => 65.0 + 6.0 * (t * 1.2 * TAU).sin(),
                    5 => 600.0 + 350.0 * (t * 3.1 * TAU).sin() * (t * 0.8 * TAU).cos(),
                    _ => 900.0 * (-x * 3.0).exp() + 60.0,
                };
                p += f / SR;
                let md = (p * TAU * [1.01, 2.0, 0.5, 3.0, 0.503, 1.41, 0.7][k]).sin() * [2.5, 1.5, 1.0, 1.0, 3.0, 2.0, 4.0][k];
                (p * TAU + md).sin()
                    * match k {
                        1 => x.powf(0.8),
                        2 | 6 => (-x * 4.0).exp(),
                        _ => (x * PI).sin().sqrt(),
                    }
                    + if k == 6 { r.noise() * (-x * 9.0).exp() * 0.6 } else { 0.0 }
            });
            lowpass(&mut m, 7500.0, 0.7);
            let s0 = center(m);
            let mut s = s0.clone();
            mix(&mut s, 0, &reverb(&s0, 1.6, 0.3, 0.01), 0.45);
            fades(&mut s, 0.002, 0.2);
            s
        },
    );
    // Everyday, 32
    push(
        &["Typing, Laptop", "Typing, Mechanical Keyboard", "Typing, Fast", "Typing, Single Keys", "Typing, Typewriter"],
        s,
        "Everyday",
        &["typing", "keyboard", "office"],
        -20.0,
        |k, r| {
            let sec = [4.0, 4.0, 3.0, 3.0, 3.5][k];
            let mut s = vec![[0.0; 2]; samples(sec + 0.3)];
            let mut t = 0.0;
            while t < sec {
                let mut m = key_press(r, [1900.0, 2600.0, 2100.0, 1500.0, 1200.0][k]);
                if k == 4 {
                    let x = struck(&[(900.0, 0.6, 0.012), (3100.0, 0.5, 0.01), (210.0, 0.8, 0.02)], 1.0, r);
                    m.resize(m.len().max(x.len()), 0.0);
                    m.iter_mut().zip(x).for_each(|(a, b)| *a += b * 0.8);
                }
                add(&mut s, samples(t), &m, r.range(0.35, 0.6), r.range(-0.3, 0.3));
                t += if r.chance(0.1) { r.range(0.3, 0.55) } else { [0.13, 0.13, 0.075, 0.4, 0.17][k] * r.range(0.6, 1.5) };
            }
            s
        },
    );
    push(
        &[
            "Footsteps, Wood",
            "Footsteps, Snow",
            "Footsteps, Gravel",
            "Footsteps, Carpet",
            "Footsteps, Running on Wood",
            "Footsteps, Slow on Gravel",
        ],
        s,
        "Everyday",
        &["footsteps", "walking"],
        -20.0,
        |k, r| steps([0, 1, 2, 3, 0, 2][k], [7, 7, 7, 6, 11, 5][k], [0.52, 0.58, 0.54, 0.56, 0.3, 0.85][k], r),
    );
    push(
        &["Door Close", "Door Open", "Door Slam", "Door Knock", "Door Creak", "Door Latch"],
        s,
        "Everyday",
        &["door", "house"],
        -18.0,
        |k, r| {
            let thud = |r: &mut Rng, v: f32| {
                struck(&[(82.0, 1.0 * v, 0.07), (165.0, 0.7, 0.05), (340.0, 0.3, 0.03), (900.0, 0.12, 0.01)], 0.4 + v * 0.3, r)
            };
            let latch = |r: &mut Rng| struck(&[(1250.0, 0.6, 0.01), (2900.0, 0.5, 0.008), (430.0, 0.4, 0.015)], 1.0, r);
            let mut s = vec![[0.0; 2]; samples(0.3)];
            match k {
                0 => {
                    add(&mut s, 0, &thud(r, 0.7), 0.7, 0.0);
                    add(&mut s, samples(0.05), &latch(r), 0.5, 0.0);
                }
                1 => {
                    add(&mut s, 0, &latch(r), 0.6, 0.0);
                    add(&mut s, samples(0.12), &latch(r), 0.35, 0.0);
                    add(&mut s, samples(0.2), &burst(0.6, 500.0, 0.6, 0.2, 0.2, r), 0.3, 0.0);
                }
                2 => add(&mut s, 0, &thud(r, 1.3), 1.2, 0.0),
                3 => [0.0, 0.19, 0.38].iter().for_each(|t| {
                    add(&mut s, samples(*t), &struck(&[(190.0, 1.0, 0.03), (410.0, 0.6, 0.02), (980.0, 0.2, 0.01)], 0.5, r), 0.9, 0.0)
                }),
                4 => {
                    let d = drift(1.8, 3.0, r);
                    let mut o = Osc { phase: 0.0 };
                    let mut m = gen_mono(1.8, |t, i| o.next(Wave::Saw, 34.0 + 70.0 * d[i]) * (t / 1.8 * PI).sin());
                    bandpass(&mut m, 950.0, 5.0);
                    add(&mut s, 0, &m, 1.4, 0.0);
                }
                _ => {
                    add(&mut s, 0, &latch(r), 0.7, 0.0);
                    add(&mut s, samples(0.07), &latch(r), 0.5, 0.0);
                }
            }
            let w = reverb(&s, 0.7, 0.5, 0.0);
            mix(&mut s, 0, &w, 0.4);
            s
        },
    );
    push(
        &["Camera Shutter", "Camera Shutter, Compact", "Camera Burst", "Film Camera Advance", "Camera Focus Beep"],
        s,
        "Everyday",
        &["camera", "photo"],
        -19.0,
        |k, r| {
            let mut s = vec![[0.0; 2]; samples(0.12)];
            let shot = |s: &mut Stereo, at: f32, f: f32, r: &mut Rng| {
                add(s, samples(at), &burst(0.05, f, 0.9, 0.0008, 0.008, r), 1.0, 0.0);
                add(s, samples(at), &struck(&[(f * 0.35, 0.5, 0.01), (f * 1.4, 0.3, 0.005)], 1.0, r), 0.5, 0.0);
                add(s, samples(at + 0.065), &burst(0.05, f * 0.8, 0.9, 0.0008, 0.012, r), 0.8, 0.0);
            };
            match k {
                0 => shot(&mut s, 0.0, 2300.0, r),
                1 => shot(&mut s, 0.0, 4200.0, r),
                2 => (0..6).for_each(|i| shot(&mut s, i as f32 * 0.15, 2600.0, r)),
                3 => {
                    (0..11).for_each(|i| add(&mut s, samples(i as f32 * 0.055), &click(1900.0, 0.004, 1.0, r), 0.4, 0.0));
                    shot(&mut s, 0.75, 2000.0, r);
                }
                _ => {
                    [0.0, 0.12].iter().for_each(|t| add(&mut s, samples(*t), &inst::note(inst::Inst::Flute, 100.0, 0.05, 0.5, r), 0.4, 0.0))
                }
            }
            s
        },
    );
    push(
        &["Page Turn", "Page Turn, Quick", "Paper Crumple", "Paper Tear"],
        s,
        "Everyday",
        &["paper", "page", "book"],
        -20.0,
        |k, r| match k {
            0 | 1 => {
                let mut s = whoosh([0.7, 0.35][k], 0.6, 900.0, 5200.0, 0.7, r);
                let c = scatter([0.7, 0.35][k], 40, r, |r, _| {
                    (click(r.range(2000.0, 6000.0), 0.0015, 1.4, r), r.range(0.03, 0.12), r.range(-0.5, 0.5))
                });
                mix(&mut s, 0, &c, 1.0);
                s
            }
            2 => scatter(1.4, 260, r, |r, _| {
                (click(r.range(1200.0, 7000.0), r.range(0.001, 0.005), 1.6, r), r.range(0.02, 0.35).powi(2) * 2.5, r.range(-0.6, 0.6))
            }),
            _ => {
                let d = drift(0.7, 40.0, r);
                let mut m = white(0.7, r);
                bandpass(&mut m, 3800.0, 0.6);
                m.iter_mut().enumerate().for_each(|(i, x)| *x *= d[i].powi(2) * (i as f32 / SR / 0.7 * PI).sin().sqrt());
                center(m)
            }
        },
    );
    push(
        &["Glass Clink", "Cup on Table", "Cutlery", "Water Pour", "Switch On Kettle", "Drawer Close"],
        s,
        "Everyday",
        &["household", "kitchen"],
        -19.0,
        |k, r| match k {
            0 => center(struck(&[(2150.0, 0.8, 0.22), (3420.0, 0.6, 0.16), (5230.0, 0.4, 0.1), (7100.0, 0.2, 0.05)], 0.9, r)),
            1 => center(struck(&[(520.0, 0.8, 0.03), (1460.0, 0.5, 0.05), (2750.0, 0.3, 0.04), (170.0, 0.7, 0.03)], 0.7, r)),
            2 => scatter(1.1, 9, r, |r, _| {
                let f = r.range(1800.0, 3300.0);
                (struck(&[(f, 0.7, 0.09), (f * 1.83, 0.5, 0.06), (f * 2.7, 0.3, 0.04)], 1.0, r), r.range(0.2, 0.5), r.range(-0.4, 0.4))
            }),
            3 => {
                let mut s = stream(2.6, 0.1, r);
                times(&mut s, |t| (t * 6.0).min(1.0) * ((2.6 - t) * 3.0).clamp(0.0, 1.0));
                s
            }
            4 => {
                let mut s = vec![[0.0; 2]; samples(2.4)];
                add(&mut s, 0, &struck(&[(700.0, 0.6, 0.012), (2100.0, 0.5, 0.008)], 1.0, r), 0.8, 0.0);
                let mut n = pink(2.3, r);
                bandpass(&mut n, 600.0, 0.6);
                shape(&mut n, 2.0, 1.0);
                add(&mut s, samples(0.1), &n, 0.6, 0.0);
                fades(&mut s, 0.001, 0.4);
                s
            }
            _ => {
                let mut s = center(burst(0.35, 700.0, 0.6, 0.25, 0.05, r));
                add(&mut s, samples(0.32), &struck(&[(130.0, 1.0, 0.04), (420.0, 0.5, 0.03), (1300.0, 0.2, 0.01)], 0.6, r), 0.9, 0.0);
                s
            }
        },
    );
    // Nature, 24
    push(
        &[
            "Rain Shower",
            "Heavy Rain Burst",
            "Rain on Window",
            "Wind Gust",
            "Howling Wind",
            "Leaves in the Wind",
            "Thunder Clap",
            "Distant Thunder",
            "Rolling Thunder",
            "Bird Chirp",
            "Bird Song",
            "Birds at Dawn",
            "Wave Crash",
            "Gentle Wave",
            "Shoreline Wash",
            "Forest Birds",
            "Branch Snap",
            "Owl-like Call",
            "Stream Trickle",
            "Water Splash",
            "Water Drops",
            "Frog-like Croak",
            "Cricket Chirp",
            "Waterfall Close",
        ],
        s,
        "Nature",
        &["nature", "outdoor"],
        -20.0,
        |k, r| {
            let mut s = match k {
                0 => rain(5.0, 0.35, r),
                1 => rain(4.0, 1.0, r),
                2 => rain(5.0, 0.05, r),
                3 => whoosh(3.2, 0.45, 160.0, 900.0, 0.9, r),
                4 => wind(6.0, 620.0, 1.0, r),
                5 => {
                    let mut s = wind(5.0, 3200.0, 0.4, r);
                    let c = scatter(5.0, 300, r, |r, _| {
                        (click(r.range(2500.0, 7000.0), 0.002, 1.3, r), r.range(0.01, 0.06), r.range(-0.9, 0.9))
                    });
                    mix(&mut s, 0, &c, 1.0);
                    s
                }
                6 => thunder(5.0, 1.0, r),
                7 => thunder(6.0, 0.1, r),
                8 => {
                    let mut s = thunder(7.0, 0.4, r);
                    mix(&mut s, samples(1.8), &thunder(5.0, 0.3, r), 0.8);
                    s
                }
                9 => birds(0.9, 1, r),
                10 => birds(3.0, 5, r),
                11 => birds(6.0, 26, r),
                12 => waves(5.0, 4.5, r),
                13 => waves(6.0, 6.5, r),
                14 => waves(7.0, 3.2, r),
                15 => {
                    let mut s = birds(6.0, 12, r);
                    mix(&mut s, 0, &wind(6.0, 700.0, 0.2, r), 0.25);
                    s
                }
                16 => {
                    let mut s = center(struck(&[(330.0, 0.8, 0.012), (1250.0, 0.7, 0.008), (3100.0, 0.4, 0.004)], 1.0, r));
                    let c = scatter(0.25, 14, r, |r, _| (click(r.range(900.0, 4000.0), 0.002, 1.2, r), r.range(0.05, 0.3), 0.0));
                    mix(&mut s, 0, &c, 1.0);
                    s
                }
                17 => {
                    let mut s = vec![[0.0; 2]; samples(2.0)];
                    for (t, d) in [(0.0, 0.35), (0.55, 0.18), (0.8, 0.6)] {
                        add(&mut s, samples(t), &chirp(390.0, 350.0, d, 6.0), 0.6, 0.0);
                    }
                    let w = reverb(&s, 2.5, 0.5, 0.05);
                    mix(&mut s, 0, &w, 0.7);
                    s
                }
                18 => stream(5.0, 0.0, r),
                19 => {
                    let mut s = center(burst(0.9, 1300.0, 0.4, 0.004, 0.13, r));
                    let c = scatter(0.9, 40, r, |r, _| {
                        (chirp(r.range(400.0, 1600.0), r.range(900.0, 2400.0), 0.03, 0.0), r.range(0.05, 0.25), r.range(-0.6, 0.6))
                    });
                    mix(&mut s, 0, &c, 1.0);
                    s
                }
                20 => {
                    let mut s = vec![[0.0; 2]; samples(3.0)];
                    for i in 0..5 {
                        let f = r.range(700.0, 1300.0);
                        add(&mut s, samples(i as f32 * 0.55 + r.range(0.0, 0.15)), &chirp(f, f * 1.9, 0.045, 0.0), 0.6, 0.0);
                    }
                    let w = reverb(&s, 2.2, 0.2, 0.01);
                    mix(&mut s, 0, &w, 0.6);
                    s
                }
                21 => {
                    let mut s = vec![[0.0; 2]; samples(1.6)];
                    for i in 0..3 {
                        let mut o = Osc { phase: 0.0 };
                        let mut m = gen_mono(0.28, |t, _| o.next(Wave::Saw, 62.0 + 20.0 * t) * (t / 0.28 * PI).sin());
                        bandpass(&mut m, 620.0, 3.0);
                        add(&mut s, samples(i as f32 * 0.5), &m, 1.2, 0.0);
                    }
                    s
                }
                22 => crickets(3.0, r),
                _ => {
                    let mut s = wide(pink(5.0, r), pink(5.0, r));
                    each(&mut s, |m| lowpass(m, 5200.0, 0.6));
                    mix(&mut s, 0, &stream(5.0, 1.0, r), 0.6);
                    s
                }
            };
            fades(&mut s, if matches!(k, 6 | 9 | 16 | 19 | 20) { 0.002 } else { 0.25 }, 0.3);
            s
        },
    );
    // Content creation, 28
    push(
        &["Cartoon Boing", "Slide Whistle Up", "Slide Whistle Down", "Sad Trombone-style Fall", "Comedy Drum Hit", "Squeak", "Silly Run"],
        s,
        "Content creation",
        &["comedy", "funny", "cartoon"],
        -18.0,
        |k, r| match k {
            0 => {
                let mut p = 0.0;
                let mut m = gen_mono(1.0, |t, _| {
                    p += (170.0 + 90.0 * (t * (9.0 + t * 14.0) * TAU).sin() * (-t * 3.0).exp()) / SR;
                    (p * TAU).sin() + 0.4 * (p * 2.0 * TAU).sin()
                });
                shape(&mut m, 0.002, 0.28);
                center(m)
            }
            1 | 2 => {
                let (a, b) = if k == 1 { (420.0, 1700.0) } else { (1700.0, 380.0) };
                center(chirp(a, b, 0.8, 14.0))
            }
            3 => tones(&[(0.0, 58.0, 0.28), (0.34, 57.0, 0.28), (0.68, 56.0, 0.28), (1.02, 55.0, 0.95)], inst::Inst::Brass, 0.8, r),
            4 => {
                let mut s = vec![[0.0; 2]; samples(1.6)];
                for (d, t, g) in [
                    (inst::Drum::Snare, 0.0, 0.8),
                    (inst::Drum::Tom, 0.16, 0.9),
                    (inst::Drum::Kick, 0.42, 1.0),
                    (inst::Drum::Crash, 0.42, 0.35),
                ] {
                    add(&mut s, samples(t), &inst::drum(d, 1.0, r), g, 0.0);
                }
                s
            }
            5 => {
                let mut s = center(chirp(1500.0, 2300.0, 0.12, 60.0));
                add(&mut s, samples(0.16), &chirp(1700.0, 1400.0, 0.1, 60.0), 0.8, 0.0);
                s
            }
            _ => tones(
                &(0..14).map(|i| (i as f32 * 0.075, 60.0 + (i * 5 % 13) as f32 + i as f32, 0.06)).collect::<Vec<_>>(),
                inst::Inst::Marimba,
                0.3,
                r,
            ),
        },
    );
    push(
        &["Small Applause", "Large Applause", "Slow Clap", "Short Applause"],
        s,
        "Content creation",
        &["applause", "crowd", "clap"],
        -19.0,
        |k, r| match k {
            2 => {
                let mut s = vec![[0.0; 2]; samples(4.5)];
                for i in 0..6 {
                    add(&mut s, samples(i as f32 * 0.72), &burst(0.09, 1250.0, 1.1, 0.0006, 0.014, r), 1.0, 0.0);
                }
                let w = reverb(&s, 1.0, 0.4, 0.01);
                mix(&mut s, 0, &w, 0.5);
                s
            }
            _ => claps([5.0, 7.0, 0.0, 2.5][k], [14, 90, 0, 30][k], r),
        },
    );
    push(
        &["Countdown Beeps", "Countdown, Final Second", "Countdown Tick Tock", "Race Countdown", "Timer Finished"],
        s,
        "Content creation",
        &["countdown", "timer"],
        -20.0,
        |k, r| {
            use inst::Inst::*;
            match k {
                0 => tones(&[(0.0, 79.0, 0.12), (1.0, 79.0, 0.12), (2.0, 79.0, 0.12), (3.0, 91.0, 0.5)], Square, 0.3, r),
                1 => tones(&[(0.0, 91.0, 0.6)], Square, 0.6, r),
                2 => {
                    let mut s = vec![[0.0; 2]; samples(5.1)];
                    for i in 0..10 {
                        add(
                            &mut s,
                            samples(i as f32 * 0.5),
                            &struck(&[(if i % 2 == 0 { 1900.0 } else { 1450.0 }, 0.8, 0.012), (3600.0, 0.3, 0.006)], 0.9, r),
                            0.7,
                            0.0,
                        );
                    }
                    s
                }
                3 => tones(&[(0.0, 60.0, 0.35), (0.8, 60.0, 0.35), (1.6, 60.0, 0.35), (2.4, 72.0, 1.0)], Organ, 0.6, r),
                _ => tones(&(0..8).map(|i| (i as f32 * 0.1 + (i / 4) as f32 * 0.25, 88.0, 0.06)).collect::<Vec<_>>(), Bell, 0.4, r),
            }
        },
    );
    push(
        &["Sparkle Reveal", "Magic Reveal", "Logo Reveal", "Golden Reveal", "Soft Reveal", "Prize Reveal"],
        s,
        "Content creation",
        &["reveal", "logo", "success"],
        -18.0,
        |k, r| {
            use inst::Inst::*;
            match k {
                0 => tones(
                    &(0..18)
                        .map(|i| (i as f32 * 0.045, 84.0 + [0.0, 4.0, 7.0, 11.0, 12.0, 16.0][i % 6] + (i / 6) as f32 * 5.0, 0.2))
                        .collect::<Vec<_>>(),
                    Bell,
                    2.2,
                    r,
                ),
                1 => {
                    let mut s = whoosh(1.0, 0.85, 700.0, 6000.0, 0.8, r);
                    mix(
                        &mut s,
                        samples(0.8),
                        &tones(&[(0.0, 72.0, 0.8), (0.05, 79.0, 0.8), (0.1, 84.0, 0.8), (0.15, 91.0, 0.8)], Bell, 2.5, r),
                        0.8,
                    );
                    s
                }
                2 => {
                    let mut s = impact(0.8, 0.3, 1.5, r);
                    mix(&mut s, 0, &tones(&[(0.0, 48.0, 1.8), (0.0, 60.0, 1.8), (0.02, 67.0, 1.8), (0.04, 76.0, 1.8)], Super, 2.5, r), 0.5);
                    s
                }
                3 => tones(
                    &[(0.0, 60.0, 0.16), (0.14, 64.0, 0.16), (0.28, 67.0, 0.16), (0.42, 72.0, 1.4), (0.42, 64.0, 1.4), (0.42, 67.0, 1.4)],
                    Brass,
                    2.0,
                    r,
                ),
                4 => tones(&[(0.0, 72.0, 1.0), (0.12, 76.0, 1.0), (0.24, 83.0, 1.2)], Glass, 2.5, r),
                _ => tones(&[(0.0, 67.0, 0.1), (0.1, 72.0, 0.1), (0.2, 76.0, 0.1), (0.3, 79.0, 0.1), (0.4, 84.0, 0.7)], Square, 0.8, r),
            }
        },
    );
    push(
        &["Swipe Up", "Swipe Down", "Like Pop", "Coin Pickup", "Subscribe Bell", "Text Pop In"],
        s,
        "Content creation",
        &["social", "short-form", "ui"],
        -19.0,
        |k, r| {
            use inst::Inst::*;
            match k {
                0 => whoosh(0.32, 0.7, 500.0, 5500.0, 0.9, r),
                1 => {
                    let s = whoosh(0.32, 0.7, 500.0, 5500.0, 0.9, r);
                    reversed(s)
                }
                2 => tones(&[(0.0, 84.0, 0.05), (0.06, 91.0, 0.1)], Marimba, 0.3, r),
                3 => tones(&[(0.0, 83.0, 0.07), (0.075, 88.0, 0.4)], Square, 0.2, r),
                4 => tones(&[(0.0, 88.0, 1.0), (0.22, 88.0, 1.0)], Bell, 1.0, r),
                _ => {
                    let mut s = whoosh(0.2, 0.8, 800.0, 4200.0, 0.9, r);
                    add(&mut s, samples(0.15), &click(980.0, 0.02, 0.05, r), 0.8, 0.0);
                    s
                }
            }
        },
    );
    // Sports and fitness, 20
    push(
        &[
            "Gym Room",
            "Weight Plate Drop",
            "Barbell Rack",
            "Plate Slide",
            "Dumbbell Set Down",
            "Jump Rope",
            "Punching Bag Hit",
            "Punching Bag Combo",
            "Whistle",
            "Buzzer",
            "Basketball Bounce",
            "Basketball Swish",
            "Crowd Cheer",
            "Crowd Murmur",
            "Bat Hit",
            "Fast Swing",
            "Heavy Swing",
            "Body Impact",
            "Boxing Bell",
            "Stadium Clap",
        ],
        s,
        "Sports and fitness",
        &["sport", "gym", "fitness"],
        -18.0,
        |k, r| {
            let iron = |r: &mut Rng, f: f32, d: f32| {
                struck(
                    &[
                        (f, 0.8, d),
                        (f * 1.47, 0.6, d * 0.8),
                        (f * 2.09, 0.5, d * 0.6),
                        (f * 3.4, 0.35, d * 0.4),
                        (f * 5.1, 0.2, d * 0.25),
                        (75.0, 0.9, 0.06),
                    ],
                    1.0,
                    r,
                )
            };
            let bag = |r: &mut Rng| {
                let mut m = struck(&[(68.0, 1.2, 0.07), (130.0, 0.7, 0.04)], 0.25, r);
                let n = burst(0.1, 700.0, 0.6, 0.001, 0.02, r);
                m.iter_mut().zip(n).for_each(|(a, b)| *a += b * 1.2);
                m
            };
            let mut s = vec![[0.0; 2]; samples(0.1)];
            let mut wet = 0.3;
            match k {
                0 => {
                    s = room(7.0, 900.0, 0.02, r);
                    times(&mut s, |_| 0.6);
                    let c = scatter(7.0, 9, r, |r, _| {
                        (iron(r, r.clone().range(420.0, 900.0), 0.12), r.clone().range(0.04, 0.16), r.clone().range(-0.9, 0.9))
                    });
                    mix(&mut s, 0, &reverb(&c, 1.6, 0.4, 0.02), 1.2);
                    mix(&mut s, 0, &murmur(7.0, 5, r), 0.3);
                    fades(&mut s, 0.4, 0.6);
                    return s;
                }
                1 => {
                    add(&mut s, 0, &iron(r, 310.0, 0.3), 1.0, 0.0);
                    add(&mut s, samples(0.17), &iron(r, 330.0, 0.2), 0.5, 0.1);
                    add(&mut s, 0, &inst::drum(inst::Drum::Taiko, 1.0, r), 0.7, 0.0);
                }
                2 => [0.0, 0.06, 0.2]
                    .iter()
                    .enumerate()
                    .for_each(|(i, t)| add(&mut s, samples(*t), &iron(r, 560.0 + i as f32 * 90.0, 0.14), 0.8 - i as f32 * 0.2, 0.0)),
                3 => {
                    let mut m = burst(0.5, 2600.0, 3.0, 0.1, 0.3, r);
                    m.iter_mut().for_each(|x| *x *= 1.5);
                    add(&mut s, 0, &m, 0.7, 0.0);
                    add(&mut s, samples(0.42), &iron(r, 480.0, 0.2), 0.9, 0.0);
                }
                4 => [0.0, 0.035].iter().for_each(|t| {
                    add(&mut s, samples(*t), &struck(&[(95.0, 1.0, 0.06), (260.0, 0.6, 0.03), (1100.0, 0.25, 0.03)], 0.5, r), 0.9, 0.0)
                }),
                5 => {
                    for i in 0..10 {
                        mix(&mut s, samples(i as f32 * 0.4), &whoosh(0.3, 0.7, 500.0, 2600.0, 0.9, r), 0.6);
                        add(&mut s, samples(i as f32 * 0.4 + 0.24), &click(1500.0, 0.004, 1.0, r), 0.7, 0.0);
                    }
                    wet = 0.15;
                }
                6 => add(&mut s, 0, &bag(r), 1.0, 0.0),
                7 => [0.0, 0.2, 0.52, 0.68, 0.86]
                    .iter()
                    .for_each(|t| add(&mut s, samples(*t), &bag(r), r.range(0.7, 1.0), r.range(-0.2, 0.2))),
                8 => {
                    let mut m = gen_mono(0.9, |t, _| {
                        (t * 2850.0 * TAU + 2.2 * (t * 41.0 * TAU).sin()).sin() + 0.5 * (t * 3080.0 * TAU).sin() + r.noise() * 0.15
                    });
                    shape(&mut m, 0.02, 9.0);
                    add(&mut s, 0, &m, 0.5, 0.0);
                }
                9 => {
                    let mut o = [Osc { phase: 0.0 }, Osc { phase: 0.5 }];
                    let mut m = gen_mono(1.3, |_, _| o[0].next(Wave::Saw, 174.0) + o[1].next(Wave::Square, 176.5) * 0.6);
                    lowpass(&mut m, 2400.0, 0.8);
                    shape(&mut m, 0.005, 20.0);
                    add(&mut s, 0, &m, 0.5, 0.0);
                }
                10 => [0.0, 0.62, 1.12, 1.5].iter().enumerate().for_each(|(i, t)| {
                    add(
                        &mut s,
                        samples(*t),
                        &struck(&[(92.0, 1.0, 0.05), (310.0, 0.6, 0.06), (720.0, 0.25, 0.03)], 0.6, r),
                        1.0 - i as f32 * 0.18,
                        0.0,
                    )
                }),
                11 => {
                    let mut m = burst(0.4, 3600.0, 0.6, 0.03, 0.09, r);
                    m.iter_mut().for_each(|x| *x *= 1.4);
                    add(&mut s, 0, &m, 1.0, 0.0);
                }
                12 | 13 => {
                    let sec = 5.0;
                    s = murmur(sec, if k == 12 { 26 } else { 18 }, r);
                    if k == 12 {
                        let mut n = wide(pink(sec, r), pink(sec, r));
                        each(&mut n, |m| bandpass(m, 1300.0, 0.7));
                        mix(&mut s, 0, &n, 1.6);
                        times(&mut s, |t| (t * 2.5).min(1.0) * ((sec - t) / 2.5).clamp(0.0, 1.0));
                    }
                    fades(&mut s, 0.2, 0.6);
                }
                14 => add(&mut s, 0, &struck(&[(520.0, 1.0, 0.03), (1180.0, 0.7, 0.03), (2600.0, 0.4, 0.015)], 1.0, r), 1.0, 0.0),
                15 => s = whoosh(0.3, 0.55, 400.0, 3800.0, 1.0, r),
                16 => s = whoosh(0.65, 0.55, 120.0, 1300.0, 1.0, r),
                17 => {
                    add(&mut s, 0, &bag(r), 1.0, 0.0);
                    add(&mut s, 0, &inst::drum(inst::Drum::Kick, 1.0, r), 0.7, 0.0);
                }
                18 => [0.0, 0.3, 0.6].iter().for_each(|t| {
                    add(
                        &mut s,
                        samples(*t),
                        &struck(&[(880.0, 0.9, 0.6), (1390.0, 0.6, 0.45), (2260.0, 0.5, 0.3), (3700.0, 0.3, 0.15)], 1.0, r),
                        0.6,
                        0.0,
                    )
                }),
                _ => {
                    for (t, big) in [(0.0, false), (0.4, false), (0.8, true), (1.6, false), (2.0, false), (2.4, true)] {
                        if big {
                            for _ in 0..24 {
                                add(
                                    &mut s,
                                    samples(t + r.range(0.0, 0.03)),
                                    &burst(0.07, r.range(900.0, 1900.0), 1.0, 0.0006, 0.012, r),
                                    0.25,
                                    r.range(-0.9, 0.9),
                                );
                            }
                        } else {
                            add(&mut s, samples(t), &inst::drum(inst::Drum::Taiko, 0.9, r), 0.8, 0.0);
                        }
                    }
                    wet = 0.6;
                }
            }
            let w = reverb(&s, 1.2, 0.4, 0.01);
            mix(&mut s, 0, &w, wet);
            s
        },
    );

    // Places, 30
    push(
        &[
            "Steady Rainfall",
            "Rain on Leaves",
            "Summer Forest",
            "Forest Edge at Dawn",
            "Ocean Shore",
            "Calm Bay",
            "Wide River",
            "Mountain Creek",
            "Fireplace",
            "Campfire at Night",
            "City Street",
            "City at Night",
            "Coffee Shop",
            "Busy Cafe",
            "Quiet Office",
            "Open Office",
            "Soft Wind",
            "Cold Wind",
            "Summer Night",
            "Night by the Lake",
            "Mountain Ridge",
            "High Meadow",
            "White Noise",
            "Bright White Noise",
            "Brown Noise",
            "Deep Brown Noise",
            "Living Room Tone",
            "Studio Room Tone",
            "Underwater",
            "Deep Sea",
        ],
        "ambience",
        "Ambience",
        &["background", "loop"],
        -26.0,
        |k, r| {
            const T: f32 = 48.0;
            let mut s = match k {
                0 => rain(T, 0.45, r),
                1 => rain(T, 0.12, r),
                2 | 3 => {
                    let mut s = birds(T, [70, 150][k - 2], r);
                    s.truncate(samples(T));
                    mix(&mut s, 0, &wind(T, 900.0, 0.1, r), 0.35);
                    if k == 3 {
                        mix(&mut s, 0, &crickets(T, r), 0.25);
                    }
                    s
                }
                4 => waves(T, 6.0, r),
                5 => waves(T, 9.0, r).iter().map(|x| [x[0] * 0.7, x[1] * 0.7]).collect(),
                6 => stream(T, 1.0, r),
                7 => stream(T, 0.15, r),
                8 => fire(T, r),
                9 => {
                    let mut s = fire(T, r);
                    mix(&mut s, 0, &crickets(T, r), 0.8);
                    s
                }
                10 => city(T, r),
                11 => {
                    let mut s = city(T, r);
                    each(&mut s, |m| lowpass(m, 900.0, 0.7));
                    mix(&mut s, 0, &crickets(T, r), 0.3);
                    s
                }
                12 | 13 => {
                    let mut s = murmur(T, [12, 26][k - 12], r);
                    mix(&mut s, 0, &room(T, 1600.0, 0.01, r), 0.25);
                    let c = scatter(T, [22, 60][k - 12], r, |r, _| {
                        let f = r.range(1900.0, 3600.0);
                        let g = r.range(0.015, 0.06);
                        let p = r.range(-0.9, 0.9);
                        (struck(&[(f, 0.7, 0.06), (f * 1.7, 0.4, 0.04)], 0.8, r), g, p)
                    });
                    let mut w = reverb(&c, 1.0, 0.4, 0.01);
                    w.truncate(samples(T));
                    mix(&mut s, 0, &w, 1.2);
                    s
                }
                14 | 15 => {
                    let mut s = room(T, 700.0, 0.015, r);
                    let keys = scatter(T, [70, 260][k - 14], r, |r, _| {
                        let (g, p) = (r.range(0.01, 0.045), r.range(-0.9, 0.9));
                        (key_press(r, 1900.0), g, p)
                    });
                    mix(&mut s, 0, &keys, 1.0);
                    if k == 15 {
                        mix(&mut s, 0, &murmur(T, 9, r), 2.2);
                    }
                    s
                }
                16 => wind(T, 420.0, 0.2, r),
                17 => wind(T, 760.0, 0.9, r),
                18 => crickets(T, r),
                19 => {
                    let mut s = crickets(T, r);
                    mix(&mut s, 0, &waves(T, 5.0, r), 0.25);
                    s
                }
                20 => {
                    let mut s = wind(T, 300.0, 0.6, r);
                    mix(&mut s, 0, &wind(T, 1100.0, 0.8, r), 0.3);
                    s
                }
                21 => {
                    let mut s = wind(T, 1500.0, 0.2, r);
                    let b = birds(T, 24, r);
                    mix(&mut s, 0, &b, 0.8);
                    s.truncate(samples(T));
                    s
                }
                22 => wide(white(T, r), white(T, r)),
                23 => {
                    let mut s = wide(white(T, r), white(T, r));
                    each(&mut s, |m| highpass(m, 1500.0, 0.6));
                    s
                }
                24 => wide(brown(T, r), brown(T, r)),
                25 => {
                    let mut s = wide(brown(T, r), brown(T, r));
                    each(&mut s, |m| lowpass(m, 180.0, 0.6));
                    s
                }
                26 => room(T, 500.0, 0.03, r),
                27 => room(T, 260.0, 0.004, r),
                _ => {
                    let mut s = wide(brown(T, r), brown(T, r));
                    each(&mut s, |m| lowpass(m, if k == 28 { 420.0 } else { 160.0 }, 1.2));
                    let b = scatter(T, if k == 28 { 260 } else { 60 }, r, |r, _| {
                        let f = r.range(180.0, 700.0);
                        let (g, p) = (r.range(0.03, 0.14), r.range(-0.8, 0.8));
                        (chirp(f, f * 1.8, r.range(0.05, 0.15), 0.0), g, p)
                    });
                    let mut w = reverb(&b, 3.0, 0.7, 0.02);
                    w.truncate(samples(T));
                    mix(&mut s, 0, &w, 0.9);
                    s
                }
            };
            s.truncate(samples(T));
            looped(s, 4.0)
        },
    );

    // Transitions, 26
    push(
        &[
            "Soft Whoosh",
            "Soft Whoosh, Long",
            "Fast Whoosh",
            "Fast Whoosh, Bright",
            "Heavy Whoosh",
            "Heavy Whoosh, Slow",
            "Reverse Sweep",
            "Reverse Cymbal Sweep",
            "Cinematic Impact Transition",
            "Impact with Riser",
            "Glitch Transition",
            "Glitch Transition, Hard",
            "Digital Sweep",
            "Digital Sweep, Down",
            "Rising Tone",
            "Falling Tone",
            "Soft Impact",
            "Bass Impact",
            "Bass Drop",
            "Echo Transition",
            "Atmospheric Swell",
            "Atmospheric Swell, Warm",
            "Pop Transition",
            "Filter Sweep Up",
            "Filter Sweep Down",
            "Tape Rewind",
        ],
        "transition",
        "Audio transitions",
        &["transition"],
        -18.0,
        |k, r| {
            let mut s = match k {
                0 => whoosh(0.8, 0.5, 250.0, 1900.0, 0.6, r),
                1 => whoosh(1.6, 0.5, 200.0, 1500.0, 0.6, r),
                2 => whoosh(0.35, 0.55, 500.0, 4200.0, 0.9, r),
                3 => whoosh(0.28, 0.5, 1500.0, 9000.0, 0.9, r),
                4 | 5 => {
                    let sec = [0.8, 1.5][k - 4];
                    let mut s = whoosh(sec, 0.55, 90.0, 900.0, 0.8, r);
                    let mut p = 0.0;
                    let m = gen_mono(sec, |t, _| {
                        let x = t / sec;
                        p += (45.0 + 45.0 * (x * PI).sin()) / SR;
                        (p * TAU).sin() * (x * PI).sin().powi(3)
                    });
                    add(&mut s, 0, &m, 0.4, 0.0);
                    s
                }
                6 => reversed(impact(0.8, 0.8, 1.6, r)),
                7 => reversed(center(inst::drum(inst::Drum::Crash, 1.0, r))),
                8 => {
                    let mut s = whoosh(0.6, 0.95, 150.0, 2600.0, 0.8, r);
                    mix(&mut s, samples(0.55), &impact(1.1, 0.4, 2.4, r), 1.0);
                    s
                }
                9 => {
                    let mut s = riser(1.4, 90.0, 900.0, 0.4, r);
                    mix(&mut s, samples(1.4), &impact(1.3, 0.5, 3.0, r), 1.0);
                    s
                }
                10 | 11 => {
                    let mut s = whoosh([0.6, 0.9][k - 10], 0.6, 300.0, 5000.0, 1.0, r);
                    let mut o = Osc { phase: 0.0 };
                    let mut f = 200.0;
                    let m = gen_mono([0.6, 0.9][k - 10], |_, i| {
                        if i % 1700 == 0 {
                            f = 90.0 * 2f32.powf(r.f() * 5.0);
                        }
                        o.next(Wave::Square, f)
                    });
                    add(&mut s, 0, &m, [0.12, 0.3][k - 10], 0.0);
                    gated(&mut s, r, 0.035, 0.72);
                    s
                }
                12..=15 => {
                    let sec = [0.9, 0.9, 1.4, 1.4][k - 12];
                    let up = k == 12 || k == 14;
                    let mut p = 0.0;
                    let m = gen_mono(sec, |t, i| {
                        let x = if up { t / sec } else { 1.0 - t / sec };
                        let f = if k < 14 { (150.0 * 20f32.powf(x) / 110.0).round() * 110.0 } else { 160.0 * 8f32.powf(x) };
                        p += f / SR;
                        let v = (p * TAU).sin() + 0.3 * (p * 2.0 * TAU).sin();
                        let _ = i;
                        v * (t / sec * PI).sin().sqrt()
                    });
                    let s0 = center(m);
                    let mut s = s0.clone();
                    mix(&mut s, 0, &reverb(&s0, 1.2, 0.3, 0.0), 0.4);
                    s
                }
                16 => impact(0.6, 0.05, 0.8, r),
                17 => impact(1.6, 0.1, 1.2, r),
                18 => {
                    let mut p = 0.0;
                    let mut m = gen_mono(1.8, |t, _| {
                        p += (30.0 + 260.0 * (-t * 3.2).exp()) / SR;
                        ((p * TAU).sin() * 2.2).tanh()
                    });
                    shape(&mut m, 0.004, 0.7);
                    center(m)
                }
                19 => {
                    let s0 = tones(&[(0.0, 67.0, 0.15), (0.0, 74.0, 0.15)], inst::Inst::Pluck, 0.0, r);
                    let mut s = s0.clone();
                    mix(&mut s, 0, &echo(&s0, 0.18, 0.62, 9), 1.2);
                    s
                }
                20 | 21 => {
                    let i = [inst::Inst::Glass, inst::Inst::Strings][k - 20];
                    let mut s = tones(&[(0.0, 48.0, 2.2), (0.0, 55.0, 2.2), (0.0, 64.0, 2.2), (0.0, 71.0, 2.2)], i, 3.0, r);
                    times(&mut s, |t| if t < 1.6 { (t / 1.6).powi(2) } else { (-(t - 1.6) * 1.6).exp() });
                    s
                }
                22 => {
                    let mut s = whoosh(0.3, 0.9, 600.0, 3500.0, 0.8, r);
                    add(&mut s, samples(0.26), &chirp(420.0, 1500.0, 0.06, 0.0), 1.0, 0.0);
                    s
                }
                23 | 24 => {
                    let up = k == 23;
                    let m = |r: &mut Rng| {
                        let mut n = pink(1.3, r);
                        let mut o = Osc { phase: 0.0 };
                        n.iter_mut().for_each(|x| *x += o.next(Wave::Saw, 82.0) * 0.12);
                        sweep(&mut n, 0, 3.5, |x| 120.0 * 60f32.powf(if up { x } else { 1.0 - x }));
                        n
                    };
                    let mut s = wide(m(r), m(r));
                    times(&mut s, |t| (t / 1.3 * PI).sin().sqrt());
                    s
                }
                _ => {
                    let d = drift(1.0, 22.0, r);
                    let mut p = 0.0;
                    let mut m = gen_mono(1.0, |t, i| {
                        p += (500.0 + 2600.0 * t + 1400.0 * d[i]) / SR;
                        ((p * TAU).sin() * 1.5).tanh() * (0.4 + d[i])
                    });
                    bandpass(&mut m, 2400.0, 0.6);
                    shape(&mut m, 0.05, 9.0);
                    center(m)
                }
            };
            fades(&mut s, 0.001, 0.05);
            s
        },
    );
    l
}
