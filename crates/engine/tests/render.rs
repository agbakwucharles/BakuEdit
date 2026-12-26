//! The compositor: right frame, right place, and no preset without an effect.
mod common;
use common::*;
use serde_json::Value;

const O: Options = Options { strict: true, proxies: false, transparent: false, plain: false };

#[test]
fn every_frame_is_the_right_one() {
    for (name, fps, r, codec) in [
        ("n30.mp4", "30", rate(30, 1), &H264[..]),
        ("n2997.mov", "30000/1001", rate(30000, 1001), &H264[..]),
        (
            "n24.webm",
            "24",
            rate(24, 1),
            &["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-g", "40", "-pix_fmt", "yuv420p"][..],
        ),
        (
            "n60.mkv",
            "60",
            rate(60, 1),
            &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error", "-pix_fmt", "yuv420p"][..],
        ),
    ] {
        let m = numbered(name, 320, 180, fps, 150, codec);
        assert_eq!((m.width, m.height), (320, 180));
        let f = |n: i64| r.frame_to_ticks(n);
        let p =
            project(320, 180, r, &[&m], vec![track("v", TrackKind::Video, vec![Clip { source_in: f(10), ..clip("a", &m, 0, f(100)) }])]);
        let mut g = renderer();
        // In order, then jumping in both directions
        for n in (0..40).chain([99, 3, 70, 69, 68, 20, 98]) {
            let b = g.pixels(&p, "main", f(n), 320, 180, &O).unwrap();
            assert_eq!(number(&b, 320, 180), n as u32 + 10, "{name} frame {n}");
        }
    }
}

#[test]
fn speed_reverse_freeze_and_ramps() {
    let m = numbered("speed.mp4", 320, 180, "30", 150, &H264);
    let r = rate(30, 1);
    let f = |n: i64| r.frame_to_ticks(n);
    let mut g = renderer();
    let mut at = |c: Clip, n: i64| {
        let p = project(320, 180, r, &[&m], vec![track("v", TrackKind::Video, vec![c])]);
        number(&g.pixels(&p, "main", f(n), 320, 180, &O).unwrap(), 320, 180)
    };
    let base = || Clip { source_in: f(20), ..clip("a", &m, 0, f(40)) };
    for n in [0, 1, 7, 39] {
        assert_eq!(at(Clip { speed: 2.0, ..base() }, n), 20 + 2 * n as u32);
        assert_eq!(at(Clip { speed: 0.5, ..base() }, n), 20 + n as u32 / 2);
        assert_eq!(at(Clip { reversed: true, ..base() }, n), 59 - n as u32);
        assert_eq!(at(Clip { freeze: true, ..base() }, n), 20);
    }
    let ramp = vec![RampPoint { at: 0.0, speed: 0.5 }, RampPoint { at: 1.0, speed: 2.5 }];
    let seen: Vec<u32> = [0, 10, 20, 30, 39].iter().map(|n| at(Clip { ramp: ramp.clone(), ..base() }, *n)).collect();
    assert_eq!(seen[0], 20);
    // The mean speed is 1.5, so the clip uses 60 frames.
    assert!(seen[4].abs_diff(77) <= 1, "{seen:?}");
    assert!(seen[1] - seen[0] < seen[4] - seen[3], "{seen:?}");
}

#[test]
fn placement_crop_opacity_and_blending() {
    let mut g = renderer();
    let mut draw = |clips: Vec<Clip>| {
        let tracks = clips.into_iter().enumerate().map(|(i, c)| track(&format!("t{i}"), TrackKind::Overlay, vec![c])).collect();
        g.pixels(&project(200, 100, rate(30, 1), &[], tracks), "main", 0, 200, 100, &O).unwrap()
    };
    let red = || solid("r", "#ff0000", 0, SEC);
    let half = |f: &dyn Fn(&mut Transform)| {
        let mut c = red();
        f(&mut c.transform);
        c
    };
    let b = draw(vec![half(&|t| {
        t.scale = 0.5;
        t.x = 0.25;
    })]);
    assert_eq!(px(&b, 200, 150, 50), [255, 0, 0, 255]);
    assert_eq!(px(&b, 200, 50, 50), [0, 0, 0, 255]);
    assert_eq!(px(&b, 200, 150, 10), [0, 0, 0, 255]);
    let b = draw(vec![half(&|t| t.crop_l = 0.5)]);
    assert_eq!((px(&b, 200, 40, 50)[0], px(&b, 200, 160, 50)[0]), (0, 255));
    let b = draw(vec![half(&|t| t.opacity = 0.5)]);
    assert!(near(px(&b, 200, 100, 50), [128, 0, 0, 255], 2));
    let b = draw(vec![half(&|t| {
        t.rotation = 90.0;
        t.scale = 0.5;
    })]);
    assert_eq!((px(&b, 200, 100, 5)[0], px(&b, 200, 100, 50)[0], px(&b, 200, 140, 50)[0]), (255, 255, 0));

    let over = |blend: Blend| vec![solid("a", "#804020", 0, SEC), Clip { id: "b".into(), blend, ..solid("b", "#4080c0", 0, SEC) }];
    for (blend, want) in [
        (Blend::Normal, [64, 128, 192]),
        (Blend::Multiply, [32, 32, 24]),
        (Blend::Screen, [160, 160, 200]),
        (Blend::Add, [192, 192, 224]),
        (Blend::Difference, [64, 64, 160]),
        (Blend::Darken, [64, 64, 32]),
        (Blend::Lighten, [128, 128, 192]),
        (Blend::Subtract, [64, 0, 0]),
    ] {
        let b = draw(over(blend));
        let p = px(&b, 200, 100, 50);
        assert!(near(p, [want[0], want[1], want[2], 255], 3), "{blend:?}: {p:?}, expected {want:?}");
    }
}

#[test]
fn masks_and_chroma_key() {
    let mut g = renderer();
    let mut draw = |c: Clip| {
        g.pixels(
            &project(
                200,
                100,
                rate(30, 1),
                &[],
                vec![track("bg", TrackKind::Video, vec![solid("bg", "#0000ff", 0, SEC)]), track("v", TrackKind::Overlay, vec![c])],
            ),
            "main",
            0,
            200,
            100,
            &O,
        )
        .unwrap()
    };
    let mask = |kind, invert| Clip {
        masks: vec![Mask { id: "m".into(), kind, invert, points: vec![[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]], ..Default::default() }],
        ..solid("r", "#ff0000", 0, SEC)
    };
    let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
    let b = draw(mask(MaskKind::Rectangle, false));
    assert_eq!((px(&b, 200, 100, 50), px(&b, 200, 10, 50), px(&b, 200, 100, 5)), (red, blue, blue));
    let b = draw(mask(MaskKind::Rectangle, true));
    assert_eq!((px(&b, 200, 100, 50), px(&b, 200, 10, 50)), (blue, red));
    let b = draw(mask(MaskKind::Ellipse, false));
    assert_eq!((px(&b, 200, 100, 50), px(&b, 200, 55, 28)), (red, blue));
    let b = draw(mask(MaskKind::Polygon, false));
    assert_eq!((px(&b, 200, 100, 80), px(&b, 200, 10, 90), px(&b, 200, 190, 90)), (red, blue, blue));

    let b = draw(Clip { chroma: Some(Chroma::default()), ..solid("k", "#00ff00", 0, SEC) });
    assert_eq!(px(&b, 200, 100, 50), blue, "green is removed");
    let b = draw(Clip { chroma: Some(Chroma::default()), ..solid("k", "#d09070", 0, SEC) });
    assert!(near(px(&b, 200, 100, 50), [208, 144, 112, 255], 6), "skin stays: {:?}", px(&b, 200, 100, 50));
}

fn presets(f: &str) -> Vec<Value> {
    serde_json::from_str(&std::fs::read_to_string(format!("{}/../../presets/{f}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap()
}

/// Everything in the asset browser must draw without a warning, change the picture, and give the same result twice.
#[test]
fn every_preset_has_an_effect() {
    let a = picture("pa.png", 640, 360, "testsrc2");
    let b = picture("pb.png", 640, 360, "gradients=n=4:seed=3");
    let (w, h) = (320, 180);
    let mut g = renderer();
    let mut check = |name: String, plain: Project, with: Project, times: &[Ticks]| {
        let mut most = 0f64;
        for t in times {
            let x = g.pixels(&plain, "main", *t, w, h, &O).unwrap();
            let y = g.pixels(&with, "main", *t, w, h, &O).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(y, g.pixels(&with, "main", *t, w, h, &O).unwrap(), "{name} is not repeatable");
            most = most.max(difference(&x, &y));
        }
        // Scratches are thin lines.
        assert!(most > if name.ends_with("filmScratches") { 0.05 } else { 0.15 }, "{name} changes nothing ({most})");
    };
    let one = |c: Clip| project(640, 360, rate(30, 1), &[&a], vec![track("v", TrackKind::Video, vec![c])]);
    let c = clip("c", &a, 0, 4 * SEC);
    for e in presets("effects") {
        let id = e["id"].as_str().unwrap();
        let mut d = c.clone();
        d.effects = vec![Effect { id: "e".into(), kind: id.into(), ..Default::default() }];
        check(format!("effect {id}"), one(c.clone()), one(d), &[SEC / 3, SEC, 2 * SEC]);
    }
    for e in presets("filters") {
        let id = e["id"].as_str().unwrap();
        let mut d = c.clone();
        d.grade = Some(Grade { filter: Some(id.into()), ..Default::default() });
        check(format!("filter {id}"), one(c.clone()), one(d.clone()), &[SEC]);
        d.grade.as_mut().unwrap().filter_amount = 0.0;
        assert!(difference(&renderer_pixels(&one(d)), &renderer_pixels(&one(c.clone()))) < 0.6, "filter {id} at zero");
    }
    for k in defs::GRADE {
        let mut d = c.clone();
        d.grade = Some(Grade { values: [(k.to_string(), 0.6)].into(), ..Default::default() });
        check(format!("grade {k}"), one(c.clone()), one(d), &[SEC]);
    }
    for e in presets("animations") {
        let id = e["id"].as_str().unwrap();
        let x = Some(Animation { preset: id.into(), duration: SEC, ..Default::default() });
        let mut d = c.clone();
        let t = match e["category"].as_str().unwrap() {
            "in" => {
                d.animations.enter = x;
                0
            }
            "out" => {
                d.animations.exit = x;
                3 * SEC
            }
            _ => {
                d.animations.cycle = x;
                SEC
            }
        };
        check(format!("animation {id}"), one(c.clone()), one(d), &(1..12).map(|k| t + SEC * k / 12).collect::<Vec<_>>());
    }
    for e in presets("transitions") {
        let id = e["id"].as_str().unwrap();
        let two = |t: Option<Transition>| {
            project(
                640,
                360,
                rate(30, 1),
                &[&a, &b],
                vec![track(
                    "v",
                    TrackKind::Video,
                    vec![clip("c", &a, 0, 2 * SEC), Clip { transition_in: t, ..clip("d", &b, 2 * SEC, 2 * SEC) }],
                )],
            )
        };
        let with = two(Some(Transition { kind: id.into(), duration: SEC, ..Default::default() }));
        check(format!("transition {id}"), two(None), with.clone(), &[SEC * 9 / 5, SEC * 21 / 10]);
        // It starts at the first clip and ends at the second one.
        let first = g2(&with, SEC * 3 / 2);
        assert!(difference(&first, &g2(&two(None), SEC * 3 / 2)) < 2.0, "{id} starts abruptly");
        assert!(difference(&g2(&with, SEC * 5 / 2 + 1), &g2(&two(None), 3 * SEC)) < 2.0, "{id} ends abruptly");
    }
}
fn g2(p: &Project, t: Ticks) -> Vec<u8> {
    thread_local!(static G: std::cell::RefCell<Renderer> = renderer().into());
    G.with_borrow_mut(|g| g.pixels(p, "main", t, 320, 180, &O).unwrap())
}
fn renderer_pixels(p: &Project) -> Vec<u8> {
    g2(p, SEC)
}

#[test]
fn text_presets_and_reveals() {
    let mut g = renderer();
    let mut lit = |c: Clip, t: Ticks| {
        let b =
            g.pixels(&project(640, 360, rate(30, 1), &[], vec![track("t", TrackKind::Text, vec![c])]), "main", t, 640, 360, &O).unwrap();
        b.as_chunks::<4>().0.iter().filter(|p| p[0].max(p[1]).max(p[2]) > 60).count()
    };
    for e in presets("text") {
        let text: Text = serde_json::from_value(e["text"].clone()).unwrap_or_else(|x| panic!("{}: {x}", e["id"]));
        assert!(lit(title("t", text, 0, 6 * SEC), 3 * SEC) > 100, "{} is invisible", e["id"]);
    }
    for unit in [Unit::Char, Unit::Word, Unit::Line] {
        for style in ["type", "fade", "rise", "pop", "slide", "blur", "wave"] {
            let t = Text {
                content: "One two three\nfour five six".into(),
                reveal: Some(Reveal { unit, style: style.into(), ..Default::default() }),
                ..Default::default()
            };
            let end = lit(title("t", t.clone(), 0, 6 * SEC), 5 * SEC);
            assert!(end > 1000, "{unit:?} {style}: {end}");
            // The first line is typed at once.
            if style != "wave" && (unit, style) != (Unit::Line, "type") {
                assert!(lit(title("t", t, 0, 6 * SEC), 0) * 3 < end, "{unit:?} {style} starts complete");
            }
        }
    }
    // Scripts beyond Latin, emoji and right-to-left text
    for s in ["Привет", "你好世界", "שלום עולם", "مرحبا", "é ü ñ ß"] {
        assert!(lit(title("t", Text { content: s.into(), ..Default::default() }, 0, SEC), 0) > 200, "{s}");
    }
}

#[test]
fn nested_sequences_adjustments_and_hidden_tracks() {
    let mut p = project(200, 100, rate(30, 1), &[], vec![track("v", TrackKind::Video, vec![solid("n", "#ffffff", 0, SEC)])]);
    p.sequences.push(Sequence {
        id: "inner".into(),
        name: "Inner".into(),
        tracks: vec![track("i", TrackKind::Video, vec![solid("x", "#00ff00", 0, SEC)])],
        ..Default::default()
    });
    let c = &mut p.sequences[0].tracks[0].clips[0];
    c.kind = ClipKind::Sequence;
    c.sequence = Some("inner".into());
    c.transform.scale = 0.5;
    p.validate().unwrap();
    let mut g = renderer();
    let b = g.pixels(&p, "main", 0, 200, 100, &O).unwrap();
    assert_eq!((px(&b, 200, 100, 50), px(&b, 200, 10, 10)), ([0, 255, 0, 255], [0, 0, 0, 255]));

    let mut adj = Clip { id: "adj".into(), kind: ClipKind::Adjustment, duration: SEC, ..Default::default() };
    adj.effects = vec![Effect { id: "e".into(), kind: "invert".into(), ..Default::default() }];
    if !defs::EFFECTS.contains_key("invert") {
        adj.effects[0].kind = presets("effects").iter().find(|e| e["name"] == "Color inversion").unwrap()["id"].as_str().unwrap().into();
    }
    p.sequences[0].tracks.push(track("a", TrackKind::Adjustment, vec![adj]));
    let b = g.pixels(&p, "main", 0, 200, 100, &O).unwrap();
    assert_eq!((px(&b, 200, 100, 50), px(&b, 200, 10, 10)), ([255, 0, 255, 255], [255, 255, 255, 255]));
    p.sequences[0].tracks[1].hidden = true;
    assert_eq!(px(&g.pixels(&p, "main", 0, 200, 100, &O).unwrap(), 200, 100, 50), [0, 255, 0, 255]);

    // A sequence may not contain itself.
    p.sequences[1].tracks[0].clips[0].kind = ClipKind::Sequence;
    p.sequences[1].tracks[0].clips[0].sequence = Some("main".into());
    assert!(p.validate().is_err());
}

#[test]
fn unknown_effects_and_missing_files_are_reported() {
    let mut m = picture("gone.png", 64, 64, "testsrc2");
    let mut g = renderer();
    let mut c = clip("c", &m, 0, SEC);
    c.effects = vec![Effect { id: "e".into(), kind: "doesNotExist".into(), ..Default::default() }];
    assert!(g.pixels(&project(64, 64, rate(30, 1), &[&m], vec![track("v", TrackKind::Video, vec![c])]), "main", 0, 64, 64, &O).is_err());
    m.path = "/nowhere/at-all.png".into();
    let p = project(64, 64, rate(30, 1), &[&m], vec![track("v", TrackKind::Video, vec![clip("c", &m, 0, SEC)])]);
    assert!(g.pixels(&p, "main", 0, 64, 64, &O).is_err(), "an export must not hide a missing file");
    g.pixels(&p, "main", 0, 64, 64, &Options::default()).unwrap();
}

#[test]
fn soft_effects_reach_past_the_edge_of_a_shape() {
    let mut g = renderer();
    let shape = Shape { kind: ShapeKind::Rectangle, w: 0.4, h: 0.4, fill: Some("#ff0000".into()), ..Shape::default() };
    let mut draw = |effects: Vec<(&str, &[(&str, f64)])>, more: &dyn Fn(&mut Clip)| {
        let mut c = Clip { kind: ClipKind::Shape, shape: Some(shape.clone()), color: None, ..solid("s", "#000000", 0, SEC) };
        c.effects = effects
            .iter()
            .enumerate()
            .map(|(i, (k, v))| Effect {
                id: format!("e{i}"),
                kind: k.to_string(),
                enabled: true,
                params: v.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            })
            .collect();
        more(&mut c);
        g.pixels(&project(300, 200, rate(30, 1), &[], vec![track("o", TrackKind::Overlay, vec![c])]), "main", 0, 300, 200, &O).unwrap()
    };
    // The shape covers 110 to 190 and 60 to 140.
    let plain = draw(vec![], &|_| ());
    assert_eq!((px(&plain, 300, 150, 100)[0], px(&plain, 300, 105, 100)[0]), (255, 0));
    for e in [("gaussianBlur", &[("amount", 100.0)][..]), ("glow", &[("amount", 100.0), ("radius", 80.0)][..])] {
        let b = draw(vec![e], &|_| ());
        let row: Vec<i32> = (0..150).map(|x| px(&b, 300, x, 100)[0] as i32).collect();
        assert!(row[104] > 20, "{}: nothing outside of the shape", e.0);
        assert!(row[0..60].iter().all(|v| *v < 3), "{}: it does not end", e.0);
        // It starts gently. A cut edge would jump from nothing to a strong color.
        for x in 1..106 {
            assert!(row[x - 1] > 10 || row[x] - row[x - 1] < 8, "{}: a step at {x}: {:?}", e.0, &row[60..112]);
        }
        // The same on every side
        for (x, y) in [(195, 100), (150, 54), (150, 145)] {
            assert!((px(&b, 300, x, y)[0] as i32 - row[104]).abs() < 6, "{}: {x},{y}", e.0);
        }
    }
    // The margin moves neither the shape nor a cut edge.
    let b = draw(vec![("gaussianBlur", &[("amount", 4.0)])], &|c| {
        c.transform.x = 0.2;
        c.transform.rotation = 90.0;
        c.transform.crop_l = 0.5;
    });
    assert_eq!((px(&b, 300, 210, 120)[0], px(&b, 300, 210, 80)[0]), (255, 0));
}

#[test]
fn hdr_recordings_look_normal() {
    // White paper, as a phone records it in HLG, and the same light in PQ. Shown unchanged it would be 191 and 148.
    for (name, transfer, signal) in [("hlg.mkv", "arib-std-b67", 767), ("pq.mkv", "smpte2084", 594)] {
        let p = DIR.path().join(name);
        let y = 64 + signal * 876 / 1023;
        ff(&[
            "-f",
            "lavfi",
            "-i",
            &format!(
                "color=black:s=64x64:r=30:d=1,format=yuv420p10le,geq=lum={y}:cb=512:cr=512,setparams=range=tv:color_primaries=bt2020:color_trc={transfer}:colorspace=bt2020nc"
            ),
            "-c:v",
            "ffv1",
            p.to_str().unwrap(),
        ]);
        let m = media(&p);
        assert!(bakuedit_engine::media::hdr::is(&m), "{}", m.color);
        let q = project(64, 64, rate(30, 1), &[&m], vec![track("v", TrackKind::Video, vec![clip("a", &m, 0, SEC)])]);
        let b = renderer().pixels(&q, "main", SEC / 2, 64, 64, &O).unwrap();
        assert!(near(px(&b, 64, 32, 32), [232, 232, 232, 255], 4), "{name}: {:?}", px(&b, 64, 32, 32));
        let t = bakuedit_engine::media::derived::thumbnail(&DIR.path().join("hdr"), &m).unwrap();
        assert!(near(px(&decode(t.to_str().unwrap(), 320, 320)[0], 320, 99, 99), [232, 232, 232, 255], 6));
    }
}

#[test]
fn corners_backdrops_curves_and_color_tables() {
    let mut g = renderer();
    let mut draw = |m: &[&Media], c: Clip| {
        g.pixels(&project(200, 100, rate(30, 1), m, vec![track("v", TrackKind::Video, vec![c])]), "main", 0, 200, 100, &O).unwrap()
    };
    // The upper right corner moves in and down.
    let mut c = solid("a", "#ff0000", 0, SEC);
    c.transform.corners = Some([0.0, 0.0, -0.3, 0.2, 0.0, 0.0, 0.0, 0.0]);
    let b = draw(&[], c);
    assert_eq!(
        [(20, 50), (100, 60), (180, 95), (190, 10), (100, 5), (180, 50)].map(|(x, y)| px(&b, 200, x, y)[0]),
        [255, 255, 255, 0, 0, 0]
    );

    // A square picture on a wide canvas leaves room on both sides.
    let m = picture("blue.png", 64, 64, "color=c=0x2040c0");
    assert_eq!(px(&draw(&[&m], clip("p", &m, 0, SEC)), 200, 10, 50), [0, 0, 0, 255]);
    let filled = Clip { backdrop: Some(Backdrop::default()), ..clip("p", &m, 0, SEC) };
    assert!(near(px(&draw(&[&m], filled), 200, 10, 50), [0x20, 0x40, 0xc0, 255], 24));
    let color = Backdrop { kind: BackdropKind::Color, color: "#00ff00".into(), ..Default::default() };
    assert_eq!(px(&draw(&[&m], Clip { backdrop: Some(color), ..clip("p", &m, 0, SEC) }), 200, 10, 50), [0, 255, 0, 255]);

    let graded = |g: Grade| Clip { grade: Some(g), ..solid("s", "#c08040", 0, SEC) };
    let invert = Grade { curves: [("master".to_string(), vec![[0.0, 1.0], [1.0, 0.0]])].into(), ..Default::default() };
    assert!(near(px(&draw(&[], graded(invert)), 200, 100, 50), [0x3f, 0x7f, 0xbf, 255], 3));
    let red = Grade { curves: [("r".to_string(), vec![[0.0, 0.0], [1.0, 0.0]])].into(), ..Default::default() };
    assert!(near(px(&draw(&[], graded(red)), 200, 100, 50), [0, 0x80, 0x40, 255], 3));

    // A table that swaps red and blue
    let f = DIR.path().join("swap.cube");
    let mut t = String::from("LUT_3D_SIZE 2\n");
    for i in 0..8 {
        t += &format!("{} {} {}\n", i >> 2 & 1, i >> 1 & 1, i & 1);
    }
    std::fs::write(&f, t).unwrap();
    let lut = Grade { lut: Some(f.to_string_lossy().into()), ..Default::default() };
    assert!(near(px(&draw(&[], graded(lut)), 200, 100, 50), [0x40, 0x80, 0xc0, 255], 3));
}
