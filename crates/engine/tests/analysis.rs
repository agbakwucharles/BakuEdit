//! Local analysis with material whose answer is known
mod common;
use bakuedit_engine::{ai, audio::analyze};
use common::*;
use serde_json::Value;

fn job(f: impl FnOnce(&bakuedit_engine::jobs::Handle) -> bakuedit_engine::error::Result<Value> + Send + 'static) -> Value {
    let l = lab();
    let j = l.jobs.wait(l.jobs.start("x", "x", f)).unwrap();
    assert_eq!(j.state, State::Done, "{:?}", j.error);
    j.result
}

#[test]
fn finds_scene_changes() {
    let p = DIR.path().join("cuts.mp4");
    ff(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=s=320x180:r=30:d=2",
        "-f",
        "lavfi",
        "-i",
        "mandelbrot=s=320x180:r=30",
        "-f",
        "lavfi",
        "-i",
        "smptebars=s=320x180:r=30:d=2",
        "-filter_complex",
        "[1:v]trim=duration=2[m];[0:v][m][2:v]concat=n=3",
        "-pix_fmt",
        "yuv420p",
        p.to_str().unwrap(),
    ]);
    let c = analyze::scenes(&p, 0.3, &Cancel::default(), |_| {}).unwrap();
    let s: Vec<f64> = c.iter().map(|t| *t as f64 / SEC as f64).collect();
    assert_eq!(s.len(), 2, "{s:?}");
    assert!((s[0] - 2.0).abs() < 0.04 && (s[1] - 4.0).abs() < 0.04, "{s:?}");
}

#[test]
fn follows_a_moving_object() {
    let (w, h, n) = (320usize, 180usize, 60usize);
    let p = DIR.path().join("ball.mp4");
    let mut child = ffmpeg::command(&ffmpeg::ffmpeg().unwrap())
        .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "gray", "-s", "320x180", "-r", "30", "-i", "-", "-pix_fmt", "yuv420p"])
        .arg(&p)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let place = |i: usize| (60.0 + i as f64 * 3.0, 90.0 + (i as f64 / 8.0).sin() * 40.0);
    {
        use std::io::Write;
        let mut s = child.stdin.take().unwrap();
        for i in 0..n {
            let (cx, cy) = place(i);
            let f: Vec<u8> = (0..w * h)
                .map(|k| {
                    let (x, y) = ((k % w) as f64, (k / w) as f64);
                    let (dx, dy) = (x - cx, y - cy);
                    if dx.abs() < 16.0 && dy.abs() < 16.0 {
                        if (dx > 0.0) ^ (dy > 0.0) { 230 } else { 30 }
                    } else {
                        (110.0 + 20.0 * (x / 9.0).sin() * (y / 7.0).cos()) as u8
                    }
                })
                .collect();
            s.write_all(&f).unwrap();
        }
    }
    assert!(child.wait().unwrap().success());
    let m = media(&p);
    let d = m.duration;
    let v = job(move |h| {
        Ok(serde_json::to_value(ai::track::track(&m, ai::track::Region { x: 60.0 / 320.0, y: 0.5, w: 0.12, h: 0.21 }, 0, d, h)?)?)
    });
    assert_eq!(v["lost"], false);
    let pts = v["points"].as_array().unwrap();
    assert!(pts.len() >= 55);
    for q in pts {
        let i = rate(30, 1).ticks_to_frame(q["t"].as_i64().unwrap() + 1000) as usize;
        let (x, y) = place(i);
        let (dx, dy) = (q["x"].as_f64().unwrap() * 320.0 - x, q["y"].as_f64().unwrap() * 180.0 - y);
        assert!(dx.hypot(dy) < 4.0, "frame {i}: off by {dx:.1}, {dy:.1}");
    }
}

#[test]
fn stabilizes() {
    let p = DIR.path().join("shaky.mp4");
    ff(&[
        "-f",
        "lavfi",
        "-i",
        "mandelbrot=s=640x360:r=30:start_scale=1:end_scale=1:maxiter=300",
        "-t",
        "2",
        "-vf",
        "crop=480:270:80+12*sin(n*1.9):45+12*cos(n*2.3)",
        "-pix_fmt",
        "yuv420p",
        p.to_str().unwrap(),
    ]);
    let m = media(&p);
    let still = |m: &Media| {
        let f = decode(&m.path, m.width, m.height);
        let (w, h) = (m.width as usize, m.height as usize);
        let mid = |b: &[u8]| (h / 4..h * 3 / 4).flat_map(|y| b[(y * w + w / 4) * 4..(y * w + w * 3 / 4) * 4].to_vec()).collect::<Vec<u8>>();
        f.windows(2).skip(20).map(|x| difference(&mid(&x[0]), &mid(&x[1]))).sum::<f64>() / (f.len() - 21) as f64
    };
    let before = still(&m);
    let (d, m2) = (DIR.path().join("stab"), m.clone());
    let v = job(move |h| Ok(serde_json::to_value(ai::stabilize::stabilize(&d, &m2, 1.0, h)?)?));
    println!("{v}");
    let after = still(&media(std::path::Path::new(v[0].as_str().unwrap())));
    println!("movement {before:.2} -> {after:.2}");
    assert!(after < before * 0.7, "{before} -> {after}");
}

/// Needs a model that is not part of the repository: BAKUEDIT_TEST_MODELS=<folder with u2netp.onnx>
#[test]
fn removes_a_background() {
    let Some(dir) = std::env::var_os("BAKUEDIT_TEST_MODELS").map(std::path::PathBuf::from) else {
        println!("skipped, no model");
        return;
    };
    let img = std::env::var("BAKUEDIT_TEST_PHOTO").unwrap();
    let m = media(std::path::Path::new(&img));
    let (cache, m2, model) = (DIR.path().join("cut"), m.clone(), dir.join("u2netp.onnx"));
    let t = std::time::Instant::now();
    let v = job(move |h| Ok(serde_json::to_value(ai::segment::cutout(&cache, &model, &m2, 0, m2.duration.max(1), h)?)?));
    println!("one picture in {:?}", t.elapsed());
    let c = Clip { cutout: Some(Cutout { cache: v.as_str().unwrap().into(), ..Default::default() }), ..clip("c", &m, 0, SEC) };
    let p = project(
        m.width,
        m.height,
        rate(30, 1),
        &[&m],
        vec![track("b", TrackKind::Video, vec![solid("b", "#00ff00", 0, SEC)]), track("v", TrackKind::Overlay, vec![c])],
    );
    let b = renderer().pixels(&p, "main", 0, m.width, m.height, &Options::default()).unwrap();
    if let Ok(o) = std::env::var("BAKUEDIT_TEST_OUT") {
        bakuedit_engine::media::derived::save_png(std::path::Path::new(&o), m.width, m.height, &b).unwrap();
    }
    let green = b.as_chunks::<4>().0.iter().filter(|p| p[1] > 240 && p[0] < 20).count() as f64 / (b.len() / 4) as f64;
    assert!((0.03..0.9).contains(&green), "{green}");

    // The same model finds the subject for reframing. Its middle is the middle of what was kept.
    let (m2, model) = (m.clone(), dir.join("u2netp.onnx"));
    let v = job(move |h| Ok(serde_json::to_value(ai::segment::centers(&model, &m2, 0, m2.duration.max(1), h)?)?));
    let kept: Vec<usize> = b.as_chunks::<4>().0.iter().enumerate().filter(|(_, p)| !(p[1] > 240 && p[0] < 20)).map(|(i, _)| i).collect();
    let x = kept.iter().map(|i| i % m.width as usize).sum::<usize>() as f64 / kept.len() as f64 / m.width as f64;
    assert!((v[0]["x"].as_f64().unwrap() - x).abs() < 0.08, "{v} and {x}");
}

/// A subject that walks through a video has to be found in every frame, not only in a single picture.
#[test]
fn removes_a_background_from_a_video() {
    let (Some(dir), Ok(img)) =
        (std::env::var_os("BAKUEDIT_TEST_MODELS").map(std::path::PathBuf::from), std::env::var("BAKUEDIT_TEST_PHOTO"))
    else {
        println!("skipped, no model");
        return;
    };
    let p = DIR.path().join("walk.mp4");
    // The photo needs a white background. It gets more room, and the camera moves over it to the right.
    let vf = "scale=360:-2,pad=1000:480:(ow-iw)/2:oh-ih:white,crop=640:480:120+60*t:0,format=yuv420p";
    ff(&["-loop", "1", "-i", &img, "-t", "2", "-r", "15", "-vf", vf, p.to_str().unwrap()]);
    let m = media(&p);
    let (cache, m2, model) = (DIR.path().join("cut2"), m.clone(), dir.join("u2netp.onnx"));
    let v = job(move |h| Ok(serde_json::to_value(ai::segment::cutout(&cache, &model, &m2, 0, m2.duration, h)?)?));
    let c = Clip { cutout: Some(Cutout { cache: v.as_str().unwrap().into(), ..Default::default() }), ..clip("c", &m, 0, 2 * SEC) };
    let tracks = vec![track("b", TrackKind::Video, vec![solid("b", "#00ff00", 0, 2 * SEC)]), track("v", TrackKind::Overlay, vec![c])];
    let p = project(m.width, m.height, rate(15, 1), &[&m], tracks);
    let mut g = renderer();
    let mut seen = vec![];
    for n in 0..29 {
        let b = g.pixels(&p, "main", rate(15, 1).frame_to_ticks(n), m.width, m.height, &Options::default()).unwrap();
        let kept: Vec<usize> = b
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| !(p[1] > 240 && p[0] < 20))
            .map(|(i, _)| i % m.width as usize)
            .collect();
        let share = kept.len() as f64 / (m.width * m.height) as f64;
        if let (Ok(o), true) = (std::env::var("BAKUEDIT_TEST_OUT"), n % 7 == 0) {
            bakuedit_engine::media::derived::save_png(std::path::Path::new(&format!("{o}-{n}.png")), m.width, m.height, &b).unwrap();
        }
        seen.push((share, kept.iter().sum::<usize>() as f64 / kept.len() as f64 / m.width as f64));
    }
    println!("{seen:.2?}");
    assert!(seen.iter().all(|s| (0.05..0.9).contains(&s.0)), "{seen:.2?}");
    // No flicker, and the kept part follows the movement.
    assert!(seen.windows(2).all(|w| (w[0].0 - w[1].0).abs() < 0.08 && (w[0].1 - w[1].1).abs() < 0.05), "{seen:.2?}");
    assert!(seen[28].1 < seen[0].1 - 0.03, "{seen:.2?}");
}

/// Longer speech in two languages, with music under it and a pause, spoken by the voices of macOS
#[cfg(target_os = "macos")]
#[test]
fn captions_stay_with_the_speech() {
    let (Some(cli), Some(models)) = (std::env::var_os("BAKUEDIT_TEST_WHISPER"), std::env::var_os("BAKUEDIT_TEST_MODELS")) else {
        println!("skipped, no speech engine");
        return;
    };
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
    };
    for (language, voice, first, second) in [
        (
            "en",
            "Samantha",
            "The harbor was quiet when we arrived early in the morning. A small boat was waiting for us near the old bridge.",
            "After breakfast we walked along the river and took many pictures of the city.",
        ),
        (
            "de",
            "Anna",
            "Der Hafen war ruhig, als wir am Morgen ankamen. Ein kleines Boot wartete neben der alten Brücke auf uns.",
            "Nach dem Frühstück gingen wir am Fluss entlang und machten viele Bilder von der Stadt.",
        ),
    ] {
        let f = |n: &str| DIR.path().join(format!("{language}-{n}")).to_string_lossy().into_owned();
        for (n, t) in [("1.aiff", first), ("2.aiff", second)] {
            assert!(std::process::Command::new("say").args(["-v", voice, "-o", &f(n), t]).status().unwrap().success());
        }
        // Four seconds of pause between both parts, and a quiet chord below everything
        let pause = media(std::path::Path::new(&f("1.aiff"))).duration;
        ff(&[
            "-i",
            &f("1.aiff"),
            "-i",
            &f("2.aiff"),
            "-f",
            "lavfi",
            "-i",
            "aevalsrc='0.02*(sin(2*PI*220*t)+sin(2*PI*277*t)+sin(2*PI*330*t))':s=22050:d=60",
            "-filter_complex",
            "[0]apad=pad_dur=4[a];[a][1]concat=n=2:v=0:a=1[s];[s][2]amix=inputs=2:duration=first:normalize=0",
            &f("all.wav"),
        ]);
        let m = media(std::path::Path::new(&f("all.wav")));
        let (d, cli, model) = (m.duration, cli.clone(), std::path::PathBuf::from(&models).join("ggml-tiny.bin"));
        let options = serde_json::from_value(serde_json::json!({ "language": language })).unwrap();
        let v = job(move |h| Ok(serde_json::to_value(ai::transcribe::transcribe(cli.as_ref(), &model, &m, 0, d, &options, h)?)?));
        let l = v.as_array().or(v["cues"].as_array()).unwrap();
        let heard = words(&l.iter().map(|c| c["text"].as_str().unwrap()).collect::<Vec<_>>().join(" "));
        let said = words(&format!("{first} {second}"));
        let right = said.iter().filter(|w| heard.contains(w)).count() as f64 / said.len() as f64;
        println!("{language}: {:.0} % of the words, {} captions", right * 100.0, l.len());
        // The smallest model makes mistakes, more of them in German.
        assert!(right > if language == "en" { 0.85 } else { 0.6 }, "{language}: {right} {heard:?}");
        // The first caption after the pause begins with the second part, not in the silence.
        let next = l.iter().filter_map(|c| c["start"].as_i64()).find(|s| *s > pause).expect("captions after the pause");
        assert!(
            (next - pause - 4 * SEC).abs() < SEC * 3 / 2,
            "{language}: starts {:.1} s after the first part",
            (next - pause) as f64 / SEC as f64
        );
    }
}

/// Needs whisper.cpp: BAKUEDIT_TEST_WHISPER=<whisper-cli>, BAKUEDIT_TEST_MODELS=<folder with ggml-tiny.bin>, BAKUEDIT_TEST_SPEECH=<recording>
#[test]
fn writes_captions() {
    let (Some(cli), Some(models), Ok(speech)) =
        (std::env::var_os("BAKUEDIT_TEST_WHISPER"), std::env::var_os("BAKUEDIT_TEST_MODELS"), std::env::var("BAKUEDIT_TEST_SPEECH"))
    else {
        println!("skipped, no speech engine");
        return;
    };
    let m = media(std::path::Path::new(&speech));
    let d = m.duration;
    let v = job(move |h| {
        Ok(serde_json::to_value(ai::transcribe::transcribe(
            cli.as_ref(),
            &std::path::PathBuf::from(models).join("ggml-tiny.bin"),
            &m,
            0,
            d,
            &serde_json::from_str(r#"{"language":"en"}"#)?,
            h,
        )?)?)
    });
    println!("{}", serde_json::to_string(&v).unwrap());
    let l = v.as_array().or(v["cues"].as_array()).unwrap();
    let all = l.iter().map(|c| c["text"].as_str().unwrap()).collect::<Vec<_>>().join(" ").to_lowercase();
    assert!(all.contains("short film") && all.contains("captions"), "{all}");
    let mut last = 0;
    for c in l {
        let (a, b) = (c["start"].as_i64().unwrap(), c["end"].as_i64().unwrap());
        assert!(a >= last && b > a && b <= d + SEC / 2, "{c}");
        last = a;
    }
}
