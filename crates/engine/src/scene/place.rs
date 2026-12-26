//! Where a layer sits on the canvas

use crate::{
    anim::{Pose, value},
    error::{Error, Result},
    media::source::Frame,
    model::{Align, Clip, Fit, Text},
    shape, text,
    time::Ticks,
};
use serde::Serialize;
use tiny_skia::{Paint, Pixmap, PixmapPaint, Rect, Transform};

/// 3 × 3 matrix, row by row
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat(pub [[f64; 3]; 3]);

impl Mat {
    pub fn scale(x: f64, y: f64) -> Mat {
        Mat([[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, 1.0]])
    }
    pub fn shift(x: f64, y: f64) -> Mat {
        Mat([[1.0, 0.0, x], [0.0, 1.0, y], [0.0, 0.0, 1.0]])
    }
    pub fn turn(deg: f64) -> Mat {
        let (s, c) = deg.to_radians().sin_cos();
        Mat([[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]])
    }
    /// `self` after `o`
    pub fn mul(&self, o: &Mat) -> Mat {
        let mut r = [[0.0; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = (0..3).map(|k| self.0[i][k] * o.0[k][j]).sum();
            }
        }
        Mat(r)
    }
    pub fn then_scale(&self, x: f64, y: f64) -> Mat {
        self.mul(&Mat::scale(x, y))
    }
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let m = &self.0;
        let w = m[2][0] * x + m[2][1] * y + m[2][2];
        ((m[0][0] * x + m[0][1] * y + m[0][2]) / w, (m[1][0] * x + m[1][1] * y + m[1][2]) / w)
    }
    pub fn invert(&self) -> Option<Mat> {
        let m = &self.0;
        let c = |a: usize, b: usize, i: usize, j: usize| m[a][i] * m[b][j] - m[a][j] * m[b][i];
        let d = m[0][0] * c(1, 2, 1, 2) - m[0][1] * c(1, 2, 0, 2) + m[0][2] * c(1, 2, 0, 1);
        if !d.is_finite() || d.abs() < 1e-9 {
            return None;
        }
        Some(Mat([
            [c(1, 2, 1, 2) / d, -c(0, 2, 1, 2) / d, c(0, 1, 1, 2) / d],
            [-c(1, 2, 0, 2) / d, c(0, 2, 0, 2) / d, -c(0, 1, 0, 2) / d],
            [c(1, 2, 0, 1) / d, -c(0, 2, 0, 1) / d, c(0, 1, 0, 1) / d],
        ]))
    }
    /// Maps the unit square to four corners: top left, top right, bottom right, bottom left.
    pub fn quad(q: [(f64, f64); 4]) -> Mat {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q;
        let (dx1, dy1, dx2, dy2) = (x1 - x2, y1 - y2, x3 - x2, y3 - y2);
        let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
        let d = dx1 * dy2 - dx2 * dy1;
        let (g, h) = if d.abs() < 1e-12 { (0.0, 0.0) } else { ((sx * dy2 - dx2 * sy) / d, (dx1 * sy - sx * dy1) / d) };
        Mat([[x1 - x0 + g * x1, x3 - x0 + h * x3, x0], [y1 - y0 + g * y1, y3 - y0 + h * y3, y0], [g, h, 1.0]])
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipBox {
    pub clip: String,
    pub track: String,
    pub locked: bool,
    pub corners: [[f64; 2]; 4],
    pub anchor: [f64; 2],
    /// Size at scale 1, as shares of the canvas
    pub size: [f64; 2],
}

pub struct Placement {
    /// Unit square of the layer to canvas pixels
    pub matrix: Mat,
    pub opacity: f64,
    /// Visible part: left, top, right, bottom
    pub crop: [f64; 4],
    center: (f64, f64),
}

impl Placement {
    pub fn of(c: &Clip, t: Ticks, pose: &Pose, w: f64, h: f64, shift: f64, (cw, ch): (f64, f64)) -> Placement {
        let f = &c.transform;
        let v = |k: &str, d: f64| value(c, k, t, d);
        let s = v("scale", f.scale) * pose.scale;
        let (sx, sy) = (s * v("scaleX", f.scale_x) * pose.scale_x, s * v("scaleY", f.scale_y) * pose.scale_y);
        let (ax, ay) = (v("anchorX", f.anchor_x), v("anchorY", f.anchor_y));
        let (x, y) = (cw * (0.5 + v("x", f.x) + pose.x), ch * (0.5 + v("y", f.y) + pose.y) + shift);
        let pivot = (x + (ax - 0.5) * w, y + (ay - 0.5) * h);
        let mut m = Mat::shift(pivot.0, pivot.1)
            .mul(&Mat::turn(v("rotation", f.rotation) + pose.rotation))
            .then_scale(sx * w, sy * h)
            .mul(&Mat::shift(-ax, -ay));
        if let Some(q) = &f.corners {
            m = m.mul(&Mat::quad([(q[0], q[1]), (1.0 + q[2], q[3]), (1.0 + q[4], 1.0 + q[5]), (q[6], 1.0 + q[7])]));
        }
        if f.flip_h {
            m = m.mul(&Mat([[-1.0, 0.0, 1.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]));
        }
        if f.flip_v {
            m = m.mul(&Mat([[1.0, 0.0, 0.0], [0.0, -1.0, 1.0], [0.0, 0.0, 1.0]]));
        }
        let crop =
            [v("cropL", f.crop_l), v("cropT", f.crop_t), 1.0 - v("cropR", f.crop_r), 1.0 - v("cropB", f.crop_b)].map(|n| n.clamp(0.0, 1.0));
        Placement { matrix: m, opacity: (v("opacity", f.opacity) * pose.opacity).clamp(0.0, 1.0), crop, center: pivot }
    }
    /// The layer got a margin on every side, as a share of its size. What was there stays in its place.
    pub fn widen(&mut self, mx: f64, my: f64) {
        let (kx, ky) = (1.0 + 2.0 * mx, 1.0 + 2.0 * my);
        self.matrix = self.matrix.mul(&Mat::shift(-mx, -my)).then_scale(kx, ky);
        // A cut edge stays where it is, and an uncut one lets the margin show.
        let at = |v: f64, m: f64, k: f64| {
            if v <= 0.0 {
                0.0
            } else if v >= 1.0 {
                1.0
            } else {
                (v + m) / k
            }
        };
        self.crop = [at(self.crop[0], mx, kx), at(self.crop[1], my, ky), at(self.crop[2], mx, kx), at(self.crop[3], my, ky)];
    }
    pub fn anchor(&self, cw: f64, ch: f64) -> [f64; 2] {
        [self.center.0 / cw, self.center.1 / ch]
    }
}

pub fn natural(w: f64, h: f64, fit: Fit, cw: f64, ch: f64, project_h: f64) -> (f64, f64) {
    let (w, h) = (w.max(1.0), h.max(1.0));
    let k = match fit {
        Fit::Contain => (cw / w).min(ch / h),
        Fit::Cover => (cw / w).max(ch / h),
        Fit::Stretch => return (cw, ch),
        Fit::None => ch / project_h,
    };
    (w * k, h * k)
}

/// How much larger than its natural size a clip gets, in steps, so that the decoder is not restarted during a zoom
pub fn largest_scale(c: &Clip) -> f64 {
    let top = |k: &str, d: f64| c.keyframes.get(k).map_or(d, |l| l.iter().map(|p| p.v).fold(0.0, f64::max));
    let f = &c.transform;
    let s = top("scale", f.scale).abs() * top("scaleX", f.scale_x).abs().max(top("scaleY", f.scale_y).abs());
    [0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0].into_iter().find(|k| s <= *k * 1.001).unwrap_or(6.0)
}

pub fn card(label: &str, w: u32, h: u32, hue: u32) -> Result<Frame> {
    let mut p = Pixmap::new(w, h).ok_or_else(|| Error::Invalid("The card has no size.".into()))?;
    let hex = |l: f64, s: f64| {
        let f = |n: f64| {
            let k = (n + hue as f64 / 30.0) % 12.0;
            ((l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0) as u8
        };
        format!("#{:02x}{:02x}{:02x}", f(0.0), f(8.0), f(4.0))
    };
    let (fw, fh) = (w as f32, h as f32);
    let area = Rect::from_xywh(0.0, 0.0, fw, fh).expect("positive size");
    let paint =
        |a: &str, b: Option<&str>| Paint { shader: shape::shader(a, b, 55.0, (0.0, 0.0, fw, fh)), anti_alias: true, ..Default::default() };
    p.fill_rect(area, &paint(&hex(0.36, 0.42), Some(&hex(0.13, 0.5))), Transform::identity(), None);
    let s = fw.min(fh);
    for (x, y, r, a) in [(0.24, 0.3, 0.42, "14"), (0.8, 0.72, 0.55, "10"), (0.62, 0.18, 0.2, "18")] {
        let mut b = tiny_skia::PathBuilder::new();
        b.push_circle(fw * x, fh * y, s * r);
        if let Some(q) = b.finish() {
            p.fill_path(&q, &paint(&format!("#ffffff{a}"), None), tiny_skia::FillRule::Winding, Transform::identity(), None);
        }
    }
    let t = Text {
        content: label.into(),
        size: (0.075 * s / fh) as f64,
        weight: 600,
        color: "#ffffffd8".into(),
        align: Align::Center,
        width: 0.86,
        ..Default::default()
    };
    let l = text::layout(&t, fw, fh)?;
    let f = text::draw(&t, &l, 0, 1)?;
    if let Some(q) = tiny_skia::PixmapRef::from_bytes(&f.data, f.w, f.h) {
        p.draw_pixmap((w as i32 - f.w as i32) / 2, (h as i32 - f.h as i32) / 2, q, &PixmapPaint::default(), Transform::identity(), None);
    }
    Ok(Frame { w, h, data: p.take() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrices_invert_and_map_corners() {
        let q = [(10.0, 5.0), (90.0, 0.0), (100.0, 80.0), (0.0, 70.0)];
        let m = Mat::quad(q);
        for ((u, v), (x, y)) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].into_iter().zip(q) {
            let (a, b) = m.apply(u, v);
            assert!((a - x).abs() < 1e-9 && (b - y).abs() < 1e-9);
            let (c, d) = m.invert().unwrap().apply(x, y);
            assert!((c - u).abs() < 1e-9 && (d - v).abs() < 1e-9);
        }
        assert!(Mat::scale(0.0, 1.0).invert().is_none());
    }

    #[test]
    fn the_anchor_stays_in_place() {
        let mut c = Clip { duration: 10, ..Default::default() };
        c.transform.anchor_x = 0.0;
        c.transform.anchor_y = 0.0;
        for (rotation, scale) in [(0.0, 1.0), (90.0, 0.5), (33.0, 2.0)] {
            c.transform.rotation = rotation;
            c.transform.scale = scale;
            let p = Placement::of(&c, 0, &Pose::default(), 100.0, 50.0, 0.0, (200.0, 100.0));
            let (x, y) = p.matrix.apply(0.0, 0.0);
            assert!((x - 50.0).abs() < 1e-9 && (y - 25.0).abs() < 1e-9);
        }
    }
}
