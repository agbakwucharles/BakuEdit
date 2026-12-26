//! Vector shapes and SVG files, drawn on the processor and used as layers.

use crate::{
    error::{Error, Result, invalid},
    media::source::Frame,
    model::{Shape, ShapeKind, color},
};
use std::{path::Path, sync::LazyLock};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, Shader, SpreadMode, Stroke,
    Transform,
};

pub fn paint_color(c: [f32; 4]) -> Color {
    let u = |v: f32| v.clamp(0.0, 1.0);
    Color::from_rgba(u(c[0]), u(c[1]), u(c[2]), u(c[3])).unwrap_or(Color::BLACK)
}

/// A flat color, or a gradient over the box at the given angle in degrees
pub fn shader<'a>(a: &str, b: Option<&str>, angle: f64, (x, y, w, h): (f32, f32, f32, f32)) -> Shader<'a> {
    let Some(b) = b else { return Shader::SolidColor(paint_color(color(a))) };
    let (s, c) = (angle.to_radians().sin() as f32, angle.to_radians().cos() as f32);
    let reach = (w * c.abs() + h * s.abs()) / 2.0;
    let (mx, my) = (x + w / 2.0, y + h / 2.0);
    LinearGradient::new(
        Point::from_xy(mx - c * reach, my - s * reach),
        Point::from_xy(mx + c * reach, my + s * reach),
        vec![GradientStop::new(0.0, paint_color(color(a))), GradientStop::new(1.0, paint_color(color(b)))],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(paint_color(color(a))))
}

pub fn round_rect(b: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.clamp(0.0, w.min(h) / 2.0);
    if r < 0.1 {
        if let Some(q) = Rect::from_xywh(x, y, w.max(0.1), h.max(0.1)) {
            b.push_rect(q);
        }
        return;
    }
    let k = r * 0.447_715;
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + k, x + k, y, x + r, y);
    b.close();
}

fn polygon(b: &mut PathBuilder, points: impl IntoIterator<Item = (f32, f32)>) {
    for (i, (x, y)) in points.into_iter().enumerate() {
        if i == 0 {
            b.move_to(x, y);
        } else {
            b.line_to(x, y);
        }
    }
    b.close();
}

/// Draws a shape. `unit` is the number of pixels in the canvas height. Returns the picture and its margin.
pub fn render(s: &Shape, unit: f32) -> Result<(Frame, f32)> {
    let (w, h) = ((s.w as f32 * unit).max(1.0), (s.h as f32 * unit).max(1.0));
    let line = if s.stroke.is_some() || matches!(s.kind, ShapeKind::Line) { (s.stroke_width as f32 * unit).max(0.0) } else { 0.0 };
    let m = (line + 2.0).ceil();
    let (pw, ph) = ((w + m * 2.0).ceil() as u32, (h + m * 2.0).ceil() as u32);
    if pw > 16384 || ph > 16384 {
        return invalid("The shape is too large.");
    }
    let mut p = Pixmap::new(pw, ph).ok_or_else(|| Error::Invalid("The shape has no size.".into()))?;
    let mut b = PathBuilder::new();
    let around = |n: usize, r: &dyn Fn(usize) -> f32| -> Vec<(f32, f32)> {
        (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                (m + w / 2.0 + a.cos() * w / 2.0 * r(i), m + h / 2.0 + a.sin() * h / 2.0 * r(i))
            })
            .collect()
    };
    let at = |x: f32, y: f32| (m + x * w, m + y * h);
    let sides = s.sides.clamp(3, 64) as usize;
    match s.kind {
        ShapeKind::Rectangle => round_rect(&mut b, m, m, w, h, s.radius as f32 * w.min(h)),
        ShapeKind::Ellipse => b.push_oval(Rect::from_xywh(m, m, w, h).expect("positive size")),
        ShapeKind::Ring => {
            b.push_oval(Rect::from_xywh(m, m, w, h).expect("positive size"));
            let k = 0.72;
            b.push_oval(Rect::from_xywh(m + w * (1.0 - k) / 2.0, m + h * (1.0 - k) / 2.0, w * k, h * k).expect("positive size"));
        }
        ShapeKind::Triangle => polygon(&mut b, [at(0.5, 0.0), at(1.0, 1.0), at(0.0, 1.0)]),
        ShapeKind::Polygon => polygon(&mut b, around(sides, &|_| 1.0)),
        ShapeKind::Star => polygon(&mut b, around(sides * 2, &|i| if i % 2 == 0 { 1.0 } else { 0.45 })),
        ShapeKind::Line => {
            let (x, y) = at(0.0, 0.5);
            b.move_to(x, y);
            b.line_to(m + w, y);
        }
        ShapeKind::Arrow => {
            polygon(&mut b, [at(0.0, 0.35), at(0.62, 0.35), at(0.62, 0.05), at(1.0, 0.5), at(0.62, 0.95), at(0.62, 0.65), at(0.0, 0.65)])
        }
        ShapeKind::Heart => {
            let c = |b: &mut PathBuilder, q: [f32; 6]| {
                b.cubic_to(m + q[0] * w, m + q[1] * h, m + q[2] * w, m + q[3] * h, m + q[4] * w, m + q[5] * h)
            };
            b.move_to(m + 0.5 * w, m + h);
            c(&mut b, [0.1, 0.7, 0.0, 0.5, 0.0, 0.3]);
            c(&mut b, [0.0, -0.05, 0.42, -0.08, 0.5, 0.24]);
            c(&mut b, [0.58, -0.08, 1.0, -0.05, 1.0, 0.3]);
            c(&mut b, [1.0, 0.5, 0.9, 0.7, 0.5, 1.0]);
            b.close();
        }
        ShapeKind::Bubble => {
            let (x, y, low) = (m, m, m + h * 0.78);
            let r = (s.radius.max(0.12) as f32 * w.min(h)).min(w * 0.17).min(h * 0.39);
            let k = r * 0.447_715;
            b.move_to(x + r, y);
            b.line_to(x + w - r, y);
            b.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
            b.line_to(x + w, low - r);
            b.cubic_to(x + w, low - k, x + w - k, low, x + w - r, low);
            b.line_to(x + w * 0.4, low);
            b.line_to(x + w * 0.19, m + h);
            b.line_to(x + w * 0.2, low);
            b.line_to(x + r, low);
            b.cubic_to(x + k, low, x, low - k, x, low - r);
            b.line_to(x, y + r);
            b.cubic_to(x, y + k, x + k, y, x + r, y);
            b.close();
        }
    }
    let path = b.finish().ok_or_else(|| Error::Invalid("The shape is empty.".into()))?;
    let area = (m, m, w, h);
    if let Some(f) = s.fill.as_deref().filter(|_| s.kind != ShapeKind::Line) {
        let paint = Paint { shader: shader(f, s.fill2.as_deref(), s.angle, area), anti_alias: true, ..Default::default() };
        p.fill_path(
            &path,
            &paint,
            if s.kind == ShapeKind::Ring { FillRule::EvenOdd } else { FillRule::Winding },
            Transform::identity(),
            None,
        );
    }
    let edge = s.stroke.as_deref().or(if s.kind == ShapeKind::Line { s.fill.as_deref() } else { None });
    if let Some(c) = edge.filter(|_| line > 0.0) {
        let paint = Paint { shader: shader(c, None, 0.0, area), anti_alias: true, ..Default::default() };
        p.stroke_path(
            &path,
            &paint,
            &Stroke { width: line, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() },
            Transform::identity(),
            None,
        );
    }
    Ok((Frame { w: pw, h: ph, data: p.take() }, m))
}

static SVG_FONTS: LazyLock<resvg::usvg::FontdbResolver> = LazyLock::new(|| {
    resvg::usvg::FontdbResolver::new(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        for f in crate::text::FONTS {
            db.load_font_data(f.to_vec());
        }
        db
    })
});

fn load_svg(path: &Path) -> Result<resvg::usvg::Tree> {
    if std::fs::metadata(path)?.len() > 20 << 20 {
        return invalid("SVG files may be up to 20 MB.");
    }
    let text = std::fs::read_to_string(path)?;
    let mut r = resvg::usvg::Resolvers { font: &*SVG_FONTS, ..Default::default() };
    // Linked files are never opened. SVG scripts do not run at all.
    r.image_href.resolve_string = Box::new(|_, _, _| None);
    resvg::usvg::Tree::from_str(&text, &Default::default(), &r).map_err(|e| Error::Invalid(format!("The SVG file cannot be read: {e}")))
}
pub fn svg_size(path: &Path) -> Result<(u32, u32)> {
    let s = load_svg(path)?.size();
    // Icons are often tiny. Vectors have no natural resolution, so report a useful one.
    let k = (1000.0 / s.width().max(s.height())).max(1.0);
    Ok(((s.width() * k).round().clamp(1.0, 8192.0) as u32, (s.height() * k).round().clamp(1.0, 8192.0) as u32))
}
pub fn render_svg(path: &Path, w: u32, h: u32) -> Result<Frame> {
    let t = load_svg(path)?;
    let mut p = Pixmap::new(w, h).ok_or_else(|| Error::Invalid("The picture has no size.".into()))?;
    let s = t.size();
    resvg::render(
        &t,
        resvg::tiny_skia::Transform::from_scale(w as f32 / s.width(), h as f32 / s.height()),
        &mut resvg::tiny_skia::PixmapMut::from_bytes(p.data_mut(), w, h).expect("same size"),
    );
    Ok(Frame { w, h, data: p.take() })
}
