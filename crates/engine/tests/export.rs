//! Exports are checked by decoding the finished files.
mod common;
use common::*;
use serde_json::Value;
use std::time::{Duration, Instant};

fn info(path: &str) -> Value {
    let o = ffmpeg::command(&ffmpeg::ffprobe().unwrap())
        .args(["-v", "error", "-show_streams", "-show_format", "-of", "json", path])
        .output()
        .unwrap();
    serde_json::from_slice(&o.stdout).unwrap()
}
fn stream<'a>(i: &'a Value, kind: &str) -> Option<&'a Value> {
    i["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == kind)
}

#[test]
fn exports_every_frame_in_order_and_equal_to_the_preview() {
    let m = numbered("ex.mp4", 320, 180, "30", 120, &H264);
    let mut c = clip("a", &m, 0, 2 * SEC);
    c.source_in = SEC;
    let p = project(320, 180, rate(30, 1), &[&m], vec![track("v", TrackKind::Video, vec![c])]);
    let lab = lab();
    let r = lab.export(&p, settings("ex-out.mp4", 320, 180, rate(30, 1))).unwrap();
    let frames = decode(&r.path, 320, 180);
    assert_eq!(frames.len(), 60);
    let mut g = renderer();
    for (i, f) in frames.iter().enumerate() {
        assert_eq!(number(f, 320, 180), 30 + i as u32);
        if i % 20 == 0 {
            let q = g.pixels(&p, "main", rate(30, 1).frame_to_ticks(i as i64), 320, 180, &Options::default()).unwrap();
            assert!(difference(f, &q) < 2.5, "frame {i}: {}", difference(f, &q));
        }
    }
    let i = info(&r.path);
    assert_eq!(stream(&i, "video").unwrap()["codec_name"], "h264");
    assert_eq!(stream(&i, "video").unwrap()["color_space"], "bt709");
    assert!((i["format"]["duration"].as_str().unwrap().parse::<f64>().unwrap() - 2.0).abs() < 0.05);
}

#[test]
fn colors_survive_an_export() {
    for (k, c) in ["#ff0000", "#20c040", "#3050d0", "#808080", "#f0e0d0"].iter().enumerate() {
        let p = project(64, 64, rate(30, 1), &[], vec![track("v", TrackKind::Video, vec![solid("s", c, 0, SEC / 2)])]);
        let r = lab().export(&p, settings(&format!("color{k}.mp4"), 64, 64, rate(30, 1))).unwrap();
        let want = color(c).map(|v| (v * 255.0).round() as u8);
        let got = px(&decode(&r.path, 64, 64)[3], 64, 32, 32);
        assert!(near(got, want, 4), "{c} became {got:?}");
    }
}

#[test]
fn formats_and_codecs() {
    let m = numbered("fmt.mp4", 128, 72, "30", 30, &H264);
    let s = tone("fmts.wav", 440.0, 1.0, 0.4);
    let mut p = project(
        128,
        72,
        rate(30, 1),
        &[&m, &s],
        vec![track("v", TrackKind::Video, vec![clip("a", &m, 0, SEC)]), track("s", TrackKind::Audio, vec![clip("b", &s, 0, SEC)])],
    );
    p.settings.background = "#102030".into();
    let lab = lab();
    let caps = ffmpeg::capabilities().unwrap();
    println!("{}", serde_json::to_string(&caps).unwrap());
    for (file, format, video, audio, vname, aname) in [
        ("f.mp4", "mp4", "h264", "aac", "h264", "aac"),
        ("f2.mp4", "mp4", "hevc", "aac", "hevc", "aac"),
        ("f3.mp4", "mp4", "av1", "aac", "av1", "aac"),
        ("f.mov", "mov", "prores", "pcm", "prores", "pcm_s16le"),
        ("f.webm", "webm", "vp9", "opus", "vp9", "opus"),
        ("f.mkv", "mkv", "h264", "flac", "h264", "flac"),
        ("f.gif", "gif", "", "", "gif", ""),
        ("f.wav", "wav", "", "pcm", "", "pcm_s16le"),
        ("f.mp3", "mp3", "", "mp3", "", "mp3"),
        ("f.m4a", "m4a", "", "aac", "", "aac"),
        ("f.flac", "flac", "", "flac", "", "flac"),
        ("f.ogg", "ogg", "", "opus", "", "opus"),
    ] {
        let r = lab
            .export(
                &p,
                export::Settings {
                    format: format.into(),
                    video: video.into(),
                    audio: audio.into(),
                    ..settings(file, 128, 72, rate(30, 1))
                },
            )
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        let i = info(&r.path);
        assert_eq!(stream(&i, "video").map_or("", |s| s["codec_name"].as_str().unwrap()), vname, "{file}");
        let a = stream(&i, "audio").map_or("", |s| s["codec_name"].as_str().unwrap());
        assert!(a == aname || (aname == "pcm_s16le" && a.starts_with("pcm_")), "{file}: {a}");
        if !vname.is_empty() {
            let f = decode(&r.path, 128, 72);
            assert!((29..=31).contains(&f.len()), "{file} has {} frames", f.len());
            if vname != "gif" {
                assert_eq!(number(&f[17], 128, 72), 17, "{file}");
            }
        }
        if !aname.is_empty() {
            let b = sound(&r.path);
            assert!((b.len() as i64 - 48000).abs() < 3000, "{file}: {} samples", b.len());
            assert!((rms(&b[12000..36000]) - 0.4 / 2f64.sqrt()).abs() < 0.03, "{file}: {}", rms(&b[12000..36000]));
        }
        assert!(!std::path::Path::new(&format!("{}.part", r.path)).exists());
    }
    // Pictures
    let r = lab.export(&p, export::Settings { format: "png".into(), ..settings("frames", 128, 72, rate(30, 1)) }).unwrap();
    assert_eq!(std::fs::read_dir(&r.path).unwrap().count(), 30);
    // Hardware, where there is any. The app falls back to software on its own.
    let r = lab.export(&p, export::Settings { hardware: true, ..settings("hw.mp4", 128, 72, rate(30, 1)) }).unwrap();
    println!("hardware request used {}", r.encoder);
    assert_eq!(number(&decode(&r.path, 128, 72)[17], 128, 72), 17);
}

#[test]
fn other_sizes_rates_and_ranges() {
    let m = numbered("sz.mp4", 320, 180, "30", 90, &H264);
    let p = project(320, 180, rate(30, 1), &[&m], vec![track("v", TrackKind::Video, vec![clip("a", &m, 0, 3 * SEC)])]);
    let lab = lab();
    let r =
        lab.export(&p, export::Settings { start: Some(SEC), end: Some(2 * SEC), ..settings("half.mp4", 640, 360, rate(60, 1)) }).unwrap();
    let f = decode(&r.path, 640, 360);
    assert_eq!(f.len(), 60);
    assert_eq!((number(&f[0], 640, 360), number(&f[59], 640, 360)), (30, 59));
    let r = lab.export(&p, settings("ntsc.mp4", 320, 180, rate(24000, 1001))).unwrap();
    assert_eq!(stream(&info(&r.path), "video").unwrap()["r_frame_rate"], "24000/1001");
}

#[test]
fn transparency() {
    let mut c = solid("s", "#ff0000", 0, SEC / 2);
    c.transform.scale = 0.5;
    c.transform.opacity = 0.5;
    let p = project(64, 64, rate(30, 1), &[], vec![track("v", TrackKind::Overlay, vec![c])]);
    let lab = lab();
    for (file, format, video) in [("t.mov", "mov", "prores"), ("t.webm", "webm", "vp9")] {
        let r = lab
            .export(
                &p,
                export::Settings {
                    format: format.into(),
                    video: video.into(),
                    transparent: true,
                    audio: "none".into(),
                    ..settings(file, 64, 64, rate(30, 1))
                },
            )
            .unwrap();
        let m = media(std::path::Path::new(&r.path));
        assert!(m.has_alpha, "{file}: {m:?}");
        // Read back by the app itself, over blue
        let q = project(
            64,
            64,
            rate(30, 1),
            &[&m],
            vec![
                track("b", TrackKind::Video, vec![solid("b", "#0000ff", 0, SEC / 3)]),
                track("v", TrackKind::Overlay, vec![clip("m", &m, 0, SEC / 3)]),
            ],
        );
        let b = renderer().pixels(&q, "main", 0, 64, 64, &Options::default()).unwrap();
        assert!(near(px(&b, 64, 3, 3), [0, 0, 255, 255], 4), "{file} {:?}", px(&b, 64, 3, 3));
        assert!(near(px(&b, 64, 32, 32), [128, 0, 128, 255], 8), "{file} {:?}", px(&b, 64, 32, 32));
    }
    assert!(
        lab.export(&p, export::Settings { transparent: true, ..settings("t.mp4", 64, 64, rate(30, 1)) }).is_err(),
        "H.264 has no transparency"
    );
}

#[test]
fn captions_embedded_beside_and_burned() {
    let words = |id: &str, s: &str, from: Ticks| Clip {
        kind: ClipKind::Caption,
        ..title(id, Text { content: s.into(), ..Default::default() }, from, SEC)
    };
    let p = project(
        320,
        180,
        rate(30, 1),
        &[],
        vec![
            track("v", TrackKind::Video, vec![solid("b", "#202020", 0, 2 * SEC)]),
            track("c", TrackKind::Caption, vec![words("x", "Hello there", 0), words("y", "Second line", SEC)]),
        ],
    );
    let lab = lab();
    let bright = |path: &str| decode(path, 320, 180)[10].as_chunks::<4>().0.iter().filter(|p| p[0] > 200).count();
    let r = lab.export(&p, export::Settings { captions: "burn".into(), ..settings("cb.mp4", 320, 180, rate(30, 1)) }).unwrap();
    assert!(bright(&r.path) > 50);
    let r = lab.export(&p, export::Settings { captions: "sidecar".into(), ..settings("cs.mp4", 320, 180, rate(30, 1)) }).unwrap();
    assert_eq!(bright(&r.path), 0);
    let srt = r.extra.iter().find(|e| e.ends_with(".srt")).unwrap();
    assert!(std::fs::read_to_string(srt).unwrap().contains("00:00:01,000 --> 00:00:02,000\nSecond line"));
    for (f, x) in [("ce.mp4", "mp4"), ("ce.mkv", "mkv")] {
        let r =
            lab.export(&p, export::Settings { captions: "embed".into(), format: x.into(), ..settings(f, 320, 180, rate(30, 1)) }).unwrap();
        assert!(stream(&info(&r.path), "subtitle").is_some(), "{f}");
        assert_eq!(bright(&r.path), 0);
    }
}

#[test]
fn cancelling_and_failing_leave_nothing_behind() {
    let p = project(1920, 1080, rate(60, 1), &[], vec![track("v", TrackKind::Video, vec![solid("b", "#202020", 0, 600 * SEC)])]);
    let l = lab();
    let s = settings("cancel.mp4", 1920, 1080, rate(60, 1));
    let path = s.path.clone();
    let (q, st, s2) = (p.clone(), l.store.clone(), s.clone());
    let id = l.jobs.start("export", "x", move |h| Ok(serde_json::to_value(export::run(&q, "main", &s2, &st, 256, h)?)?));
    let t = Instant::now();
    while l.jobs.get(id).unwrap().progress.is_none_or(|p| p < 0.001) && t.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let t = Instant::now();
    l.jobs.cancel(id);
    assert_eq!(l.jobs.wait(id).unwrap().state, State::Cancelled);
    assert!(t.elapsed() < Duration::from_secs(5));
    let left: Vec<_> =
        std::fs::read_dir(DIR.path()).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("cancel")).collect();
    assert!(left.is_empty() && !std::path::Path::new(&path).exists(), "{left:?}");

    // An existing file survives a failed export.
    let m = Media { path: "/nowhere/x.mp4".into(), ..numbered("fail.mp4", 64, 36, "30", 30, &H264) };
    let keep = settings("keep.mp4", 64, 36, rate(30, 1));
    std::fs::write(&keep.path, "precious").unwrap();
    let e = l
        .export(&project(64, 36, rate(30, 1), &[&m], vec![track("v", TrackKind::Video, vec![clip("a", &m, 0, SEC)])]), keep.clone())
        .unwrap_err();
    assert!(e.contains("Failed"), "{e}");
    assert_eq!(std::fs::read(&keep.path).unwrap(), b"precious");
    let bad = export::Settings { path: "/nowhere/at/all.mp4".into(), ..keep };
    assert!(
        l.export(&project(64, 36, rate(30, 1), &[], vec![track("v", TrackKind::Video, vec![solid("a", "#fff", 0, SEC)])]), bad).is_err()
    );
}

#[test]
fn another_shape_gets_bars_and_no_distortion() {
    // A full canvas of red in 16:9, exported as a square with a green background
    let mut p = project(320, 180, rate(30, 1), &[], vec![track("v", TrackKind::Video, vec![solid("s", "#ff0000", 0, SEC / 2)])]);
    p.settings.background = "#00ff00".into();
    let lab = lab();
    let r = lab.export(&p, settings("sq.mp4", 320, 320, rate(30, 1))).unwrap();
    let f = decode(&r.path, 320, 320).remove(0);
    assert!(near(px(&f, 320, 160, 160), [255, 0, 0, 255], 8), "{:?}", px(&f, 320, 160, 160));
    for y in [10, 60, 260, 310] {
        assert!(near(px(&f, 320, 160, y), [0, 255, 0, 255], 12), "{y} {:?}", px(&f, 320, 160, y));
    }
    assert!(
        near(px(&f, 320, 160, 80), [255, 0, 0, 255], 12) && near(px(&f, 320, 160, 240), [255, 0, 0, 255], 12),
        "the picture keeps its shape"
    );
}
