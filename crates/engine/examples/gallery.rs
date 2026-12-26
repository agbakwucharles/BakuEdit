//! Draws every preset onto labelled sheets, for people to look at: cargo run --example gallery -- <folder>
#[path = "../tests/common/mod.rs"]
mod common;
use bakuedit_engine::media::derived::save_png;
use common::*;
use serde_json::Value;

struct Sheet {
    w: u32,
    h: u32,
    cells: Vec<Vec<u8>>,
    per_row: usize,
}
impl Sheet {
    fn save(self, name: &str) {
        let rows = self.cells.len().div_ceil(self.per_row);
        let (cw, ch) = (self.w as usize, self.h as usize);
        let tw = cw * self.per_row;
        let mut out = vec![30u8; tw * ch * rows * 4];
        for (i, c) in self.cells.iter().enumerate() {
            for y in 0..ch {
                let o = ((i / self.per_row * ch + y) * tw + i % self.per_row * cw) * 4;
                out[o..o + cw * 4].copy_from_slice(&c[y * cw * 4..(y + 1) * cw * 4]);
            }
        }
        let p = std::path::PathBuf::from(std::env::args().nth(1).unwrap()).join(name);
        save_png(&p, tw as u32, (ch * rows) as u32, &out).unwrap();
        println!("{}", p.display());
    }
}
fn label(s: &str) -> Clip {
    let mut c = title(
        "label",
        Text { content: s.into(), size: 0.075, background: Some("#000000d0".into()), padding: 0.2, ..Default::default() },
        0,
        10 * SEC,
    );
    c.transform.y = 0.44;
    c
}

fn main() {
    let photo = std::env::args().nth(2).map(|p| media(std::path::Path::new(&p)));
    let a = photo.unwrap_or_else(|| picture("a.png", 1280, 720, "testsrc2"));
    let b = picture("b.png", 1280, 720, "gradients=n=4:seed=7:type=radial");
    let (w, h) = (320, 180);
    let mut r = renderer();
    let read = |f: &str| -> Vec<Value> {
        serde_json::from_str(&std::fs::read_to_string(format!("{}/../../presets/{f}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap()
    };
    let mut shot =
        |p: &Project, t: Ticks, w: u32, h: u32| r.pixels(p, "main", t, w, h, &Options { strict: true, ..Default::default() }).unwrap();

    let mut s = Sheet { w, h, cells: vec![], per_row: 6 };
    for (list, effect) in [("effects", true), ("filters", false)] {
        for e in read(list) {
            let mut c = clip("c", &a, 0, 10 * SEC);
            if effect {
                c.effects = vec![Effect { id: "e".into(), kind: e["id"].as_str().unwrap().into(), ..Default::default() }];
            } else {
                c.grade = Some(Grade { filter: Some(e["id"].as_str().unwrap().into()), ..Default::default() });
            }
            s.cells.push(shot(
                &project(
                    1280,
                    720,
                    rate(30, 1),
                    &[&a],
                    vec![track("v", TrackKind::Video, vec![c]), track("t", TrackKind::Text, vec![label(e["name"].as_str().unwrap())])],
                ),
                2 * SEC,
                w,
                h,
            ));
        }
    }
    s.save("effects.png");

    let mut s = Sheet { w: 256, h: 144, cells: vec![], per_row: 8 };
    for e in read("transitions") {
        let (c, mut d) = (clip("c", &a, 0, 2 * SEC), clip("d", &b, 2 * SEC, 2 * SEC));
        d.transition_in = Some(Transition { kind: e["id"].as_str().unwrap().into(), duration: SEC, ..Default::default() });
        let p = project(
            1280,
            720,
            rate(30, 1),
            &[&a, &b],
            vec![track("v", TrackKind::Video, vec![c, d]), track("t", TrackKind::Text, vec![label(e["name"].as_str().unwrap())])],
        );
        for k in [55, 70, 80, 95] {
            s.cells.push(shot(&p, SEC * (100 + k) / 100, 256, 144));
        }
    }
    s.save("transitions.png");

    let mut s = Sheet { w: 200, h: 112, cells: vec![], per_row: 10 };
    for e in read("animations") {
        let mut c = clip("c", &a, 0, 4 * SEC);
        c.transform.scale = 0.5;
        let a1 = Animation { preset: e["id"].as_str().unwrap().into(), duration: SEC, ..Default::default() };
        let from = match e["category"].as_str().unwrap() {
            "in" => {
                c.animations.enter = Some(a1);
                0
            }
            "out" => {
                c.animations.exit = Some(a1);
                3 * SEC
            }
            _ => {
                c.animations.cycle = Some(a1);
                SEC
            }
        };
        let p = project(
            1280,
            720,
            rate(30, 1),
            &[&a],
            vec![track("v", TrackKind::Video, vec![c]), track("t", TrackKind::Text, vec![label(e["name"].as_str().unwrap())])],
        );
        for k in [5, 25, 45, 65, 90] {
            s.cells.push(shot(&p, from + SEC * k / 100, 200, 112));
        }
    }
    s.save("animations.png");

    let mut s = Sheet { w: 384, h: 216, cells: vec![], per_row: 5 };
    for e in read("text") {
        let text: Text = serde_json::from_value(e["text"].clone()).unwrap();
        let mut c = title("c", text, 0, 6 * SEC);
        c.transform.x = e["x"].as_f64().unwrap_or(0.0);
        c.transform.y = e["y"].as_f64().unwrap_or(0.0);
        if let Some(l) = e["effects"].as_array() {
            c.effects = l.iter().map(|x| serde_json::from_value(x.clone()).unwrap()).collect();
        }
        let mut l = label(e["name"].as_str().unwrap());
        l.transform.y = -0.44;
        s.cells.push(shot(
            &project(
                1280,
                720,
                rate(30, 1),
                &[&b],
                vec![
                    track("v", TrackKind::Video, vec![clip("bg", &b, 0, 6 * SEC)]),
                    track("t", TrackKind::Text, vec![c]),
                    track("l", TrackKind::Text, vec![l]),
                ],
            ),
            3 * SEC,
            384,
            216,
        ));
    }
    s.save("text.png");

    let mut s = Sheet { w: 256, h: 144, cells: vec![], per_row: 5 };
    use ShapeKind::*;
    for (i, k) in [Rectangle, Ellipse, Triangle, Star, Polygon, Line, Arrow, Heart, Ring, Bubble].into_iter().enumerate() {
        let sh = Shape {
            kind: k,
            w: 0.6,
            h: 0.5,
            fill2: (i % 2 == 0).then(|| "#ffb000".into()),
            stroke: (i % 3 == 0).then(|| "#ffffff".into()),
            radius: 0.1,
            ..Default::default()
        };
        let c = Clip { id: "c".into(), kind: ClipKind::Shape, shape: Some(sh), duration: SEC, ..Default::default() };
        s.cells.push(shot(&project(1280, 720, rate(30, 1), &[], vec![track("v", TrackKind::Overlay, vec![c])]), 0, 256, 144));
    }
    s.save("shapes.png");
}
