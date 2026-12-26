//! The mixer, through exported files and through its own output
mod common;
use bakuedit_engine::audio::{analyze, mixer::Mixer};
use common::*;

fn mix(p: &Project) -> Vec<[f32; 2]> {
    let l = lab();
    for (c, m) in bakuedit_engine::audio::mixer::sounding(p, "main") {
        l.store.prepare(&c, &m, &Cancel::default(), &mut |_| {}).unwrap();
    }
    let n = bakuedit_engine::time::to_samples(p.sequences[0].duration(), 48000) as usize;
    let mut x = Mixer::new(l.store.clone());
    let mut out = vec![];
    while out.len() < n {
        out.extend(x.read(p, "main", 1024.min(n - out.len())).unwrap());
    }
    out
}
fn sine(p: f64) -> f64 {
    p / 2f64.sqrt()
}
fn at(b: &[[f32; 2]], from: f64, to: f64) -> &[[f32; 2]] {
    &b[(from * 48000.0) as usize..(to * 48000.0) as usize]
}
fn one(m: &Media, f: impl Fn(&mut Clip)) -> Project {
    let mut c = clip("c", m, 0, m.duration);
    f(&mut c);
    let mut p = project(64, 64, rate(30, 1), &[m], vec![track("a", TrackKind::Audio, vec![c])]);
    p.settings.limiter = false;
    p
}
/// Zero crossings give the frequency.
fn hertz(b: &[[f32; 2]]) -> f64 {
    b.windows(2).filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0).count() as f64 * 48000.0 / b.len() as f64
}

#[test]
fn levels_fades_pan_and_keyframes() {
    let m = tone("lv.wav", 440.0, 2.0, 0.5);
    let b = mix(&one(&m, |_| {}));
    assert!((rms(&b) - sine(0.5)).abs() < 0.005);
    let b = mix(&one(&m, |c| c.audio.volume = 0.5));
    assert!((rms(&b) - sine(0.25)).abs() < 0.005);
    let b = mix(&one(&m, |c| c.audio.gain_db = -6.0206));
    assert!((rms(&b) - sine(0.25)).abs() < 0.005);
    let b = mix(&one(&m, |c| c.audio.muted = true));
    assert_eq!(rms(&b), 0.0);
    let b = mix(&one(&m, |c| c.audio.pan = -1.0));
    assert!(b.iter().map(|s| s[1].abs()).fold(0.0, f32::max) < 1e-3);
    assert!(rms(&b) > 0.3);
    let b = mix(&one(&m, |c| {
        c.audio.fade_in = SEC;
        c.audio.fade_out = SEC / 2;
    }));
    assert!(rms(at(&b, 0.0, 0.05)) < 0.03 && rms(at(&b, 1.1, 1.4)) > 0.34 && rms(at(&b, 1.96, 2.0)) < 0.05);
    let b = mix(&one(&m, |c| {
        c.keyframes.insert(
            "volume".into(),
            vec![Keyframe { t: 0, v: 0.0, ..Default::default() }, Keyframe { t: 2 * SEC, v: 1.0, ..Default::default() }],
        );
    }));
    assert!((rms(at(&b, 0.98, 1.02)) - sine(0.25)).abs() < 0.02);
}

#[test]
fn speed_and_pitch() {
    let m = tone("sp.wav", 440.0, 4.0, 0.5);
    let f = |c: &dyn Fn(&mut Clip)| {
        let b = mix(&one(&m, |x| {
            x.duration = SEC;
            c(x)
        }));
        (hertz(at(&b, 0.2, 0.8)), rms(at(&b, 0.2, 0.8)))
    };
    for (what, got, want) in [
        ("plain", f(&|_| {}), 440.0),
        ("double speed, kept pitch", f(&|c| c.speed = 2.0), 440.0),
        ("double speed", f(&|c| (c.speed, c.preserve_pitch) = (2.0, false)), 880.0),
        ("octave up", f(&|c| c.audio.pitch = 12.0), 880.0),
        ("reversed", f(&|c| c.reversed = true), 440.0),
    ] {
        assert!((got.0 - want).abs() < 12.0 && got.1 > 0.28, "{what}: {got:?}");
    }
}

#[test]
fn tracks_solo_ducking_and_limiter() {
    let (a, b) = (tone("ta.wav", 300.0, 3.0, 0.7), tone("tb.wav", 500.0, 1.0, 0.7));
    let mut p = project(
        64,
        64,
        rate(30, 1),
        &[&a, &b],
        vec![
            track("music", TrackKind::Audio, vec![clip("a", &a, 0, 3 * SEC)]),
            track("voice", TrackKind::Audio, vec![clip("b", &b, SEC, SEC)]),
        ],
    );
    p.settings.limiter = false;
    assert!(mix(&p).iter().any(|s| s[0].abs() > 1.2));
    p.settings.limiter = true;
    let b1 = mix(&p);
    assert!(b1.iter().all(|s| s[0].abs() <= 1.0 && s[1].abs() <= 1.0));
    // The limiter leaves quiet passages alone.
    assert!((rms(at(&b1, 0.2, 0.8)) - sine(0.7)).abs() < 0.01);
    p.sequences[0].tracks[1].solo = true;
    let b1 = mix(&p);
    assert!(rms(at(&b1, 0.0, 0.9)) < 1e-4 && rms(at(&b1, 1.2, 1.8)) > 0.4);
    p.sequences[0].tracks[1].solo = false;
    p.sequences[0].tracks[1].volume = 0.05;
    p.sequences[0].tracks[0].duck = Some(Duck { source: "voice".into(), amount_db: 20.0, ..Default::default() });
    p.sequences[0].tracks[0].volume = 0.5;
    let b1 = mix(&p);
    let (before, during, after) = (rms(at(&b1, 0.2, 0.9)), rms(at(&b1, 1.4, 1.9)), rms(at(&b1, 2.7, 2.95)));
    assert!(during < before * 0.2 && after > before * 0.8, "{before} {during} {after}");
}

#[test]
fn effects_change_the_sound() {
    let m = tone("fx.wav", 80.0, 2.0, 0.3);
    let plain = rms(at(&mix(&one(&m, |_| {})), 0.5, 1.5));
    let low = rms(at(&mix(&one(&m, |c| c.audio.eq = [-18.0, 0.0, 0.0, 0.0])), 0.5, 1.5));
    assert!(low < plain * 0.4, "{low} of {plain}");
    let n = DIR.path().join("noise.wav");
    ff(&["-f", "lavfi", "-i", "anoisesrc=a=0.05:c=white:d=3:r=48000:seed=1", n.to_str().unwrap()]);
    let n = media(&n);
    let plain = rms(at(&mix(&one(&n, |_| {})), 1.0, 2.5));
    let quiet = rms(at(&mix(&one(&n, |c| c.audio.denoise = 1.0)), 1.0, 2.5));
    assert!(quiet < plain * 0.6, "{quiet} of {plain}");
    for f in [|c: &mut Clip| c.audio.voice = true, |c: &mut Clip| c.audio.compress = 1.0, |c: &mut Clip| c.audio.limit = true]
        as [fn(&mut Clip); 3]
    {
        assert!(rms(at(&mix(&one(&m, f)), 0.5, 1.5)) > 0.01);
    }
}

#[test]
fn crossfade_keeps_the_level() {
    let m = tone("cf.wav", 440.0, 4.0, 0.5);
    let mut d = Clip { source_in: SEC, ..clip("d", &m, 2 * SEC, SEC) };
    d.transition_in = Some(Transition { duration: SEC / 2, ..Default::default() });
    let mut p = project(64, 64, rate(30, 1), &[&m], vec![track("a", TrackKind::Audio, vec![clip("c", &m, 0, 2 * SEC), d])]);
    p.settings.limiter = false;
    let b = mix(&p);
    for i in 0..29 {
        let r = rms(at(&b, i as f64 / 10.0, i as f64 / 10.0 + 0.1));
        assert!(r > 0.2 && r < 0.55, "{i}: {r}");
    }
}

#[test]
fn finds_beats_silence_and_loudness() {
    // 120 beats per minute
    let p = DIR.path().join("beats.wav");
    ff(&[
        "-f",
        "lavfi",
        "-i",
        "aevalsrc=0.8*sin(2*PI*60*t)*exp(-18*mod(t\\,0.5))+0.02*random(0)*exp(-40*mod(t\\,0.5)):s=48000:d=16",
        p.to_str().unwrap(),
    ]);
    let m = media(&p);
    let l = lab();
    let pcm = l.store.base(&m, &Cancel::default(), &mut |_| {}).unwrap();
    let b = analyze::beats(&pcm, &Cancel::default()).unwrap();
    let v = serde_json::to_value(&b).unwrap();
    println!("{v}");
    let bpm = v["bpm"].as_f64().unwrap();
    assert!((bpm - 120.0).abs() < 2.0 || (bpm - 60.0).abs() < 1.0, "{bpm}");
    let times: Vec<f64> = v["beats"].as_array().unwrap().iter().map(|t| t.as_i64().unwrap() as f64 / SEC as f64).collect();
    let good = times.iter().filter(|t| ((*t * 2.0).round() / 2.0 - *t).abs() < 0.05).count();
    assert!(good * 10 >= times.len() * 9 && times.len() >= 14, "{times:?}");

    let p = DIR.path().join("gaps.wav");
    ff(&["-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*300*t)*lt(mod(t\\,2)\\,1):s=48000:d=6", p.to_str().unwrap()]);
    let m = media(&p);
    let pcm = l.store.base(&m, &Cancel::default(), &mut |_| {}).unwrap();
    let s = serde_json::to_value(analyze::silence(&pcm, -40.0, 0.4, &Cancel::default()).unwrap()).unwrap();
    println!("{s}");
    assert_eq!(s.as_array().unwrap().len(), 3);
    let t = tone("lufs.wav", 1000.0, 5.0, 0.1);
    let v = serde_json::to_value(analyze::loudness(std::path::Path::new(&t.path), 0.0, 5.0, &Cancel::default()).unwrap()).unwrap();
    println!("{v}");
    // A 1 kHz tone at -20 dBFS peak in both channels measures about -20 LUFS.
    assert!((v["integrated"].as_f64().or(v["lufs"].as_f64()).unwrap() + 20.0).abs() < 1.0);
}
