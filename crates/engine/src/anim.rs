//! Easing, keyframes and animation presets. `src/animations/evaluate.ts` implements the same rules;
//! `tests/fixtures/easing.json` keeps the two in step.

use crate::{
    defs::{ANIMATIONS, Point},
    model::{Animation, Clip, Ease, Keyframe},
    time::{Ticks, seconds},
};

pub fn ease(e: &Ease, x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    match e {
        Ease::Bezier([x1, y1, x2, y2]) => bezier(x1.clamp(0.0, 1.0), *y1, x2.clamp(0.0, 1.0), *y2, x),
        Ease::Named(n) => match n.as_str() {
            "easeIn" => x * x * x,
            "easeOut" => 1.0 - (1.0 - x).powi(3),
            "easeInOut" => {
                if x < 0.5 {
                    4.0 * x * x * x
                } else {
                    1.0 - (2.0 - 2.0 * x).powi(3) / 2.0
                }
            }
            "bounce" => bounce(x),
            "elastic" => {
                if x == 0.0 || x == 1.0 {
                    x
                } else {
                    (2f64).powf(-10.0 * x) * ((x * 10.0 - 0.75) * std::f64::consts::TAU / 3.0).sin() + 1.0
                }
            }
            "step" => {
                if x < 1.0 {
                    0.0
                } else {
                    1.0
                }
            }
            _ => x,
        },
    }
}

fn bounce(x: f64) -> f64 {
    let (n, d) = (7.5625, 2.75);
    let f = |o: f64, add: f64| n * (x - o / d).powi(2) + add;
    if x < 1.0 / d {
        n * x * x
    } else if x < 2.0 / d {
        f(1.5, 0.75)
    } else if x < 2.5 / d {
        f(2.25, 0.9375)
    } else {
        f(2.625, 0.984375)
    }
}

fn bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let at = |a: f64, b: f64, t: f64| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    // Bisection never fails, and 40 steps are more exact than any screen.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

/// Value of a keyframed parameter at `t`, counted from the start of the clip
pub fn keyframes(k: &[Keyframe], t: Ticks) -> Option<f64> {
    let first = k.first()?;
    if t <= first.t {
        return Some(first.v);
    }
    let i = k.partition_point(|p| p.t <= t);
    let a = &k[i - 1];
    let Some(b) = k.get(i) else { return Some(a.v) };
    Some(a.v + (b.v - a.v) * ease(&a.e, (t - a.t) as f64 / (b.t - a.t) as f64))
}

/// The keyframed value of a clip's parameter, or `fixed` without keyframes
pub fn value(clip: &Clip, path: &str, t: Ticks, fixed: f64) -> f64 {
    clip.keyframes.get(path).and_then(|k| keyframes(k, t)).filter(|v| v.is_finite()).unwrap_or(fixed)
}

fn points(p: &[Point], x: f64, linear: bool) -> f64 {
    let i = p.partition_point(|q| q.t <= x).clamp(1, p.len() - 1);
    let (a, b) = (&p[i - 1], &p[i]);
    let f = ((x - a.t) / (b.t - a.t)).clamp(0.0, 1.0);
    a.v + (b.v - a.v) * if linear { f } else { ease(&a.e, f) }
}

/// What animation presets add to a layer
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotation: f64,
    pub opacity: f64,
    pub blur: f64,
    pub wipe: f64,
    pub wipe_angle: f64,
    pub iris: f64,
}
impl Default for Pose {
    fn default() -> Self {
        Pose {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            blur: 0.0,
            wipe: 1.0,
            wipe_angle: 0.0,
            iris: 1.0,
        }
    }
}
impl Pose {
    pub fn get_mut(&mut self, k: &str) -> Option<&mut f64> {
        Some(match k {
            "x" => &mut self.x,
            "y" => &mut self.y,
            "scale" => &mut self.scale,
            "scaleX" => &mut self.scale_x,
            "scaleY" => &mut self.scale_y,
            "rotation" => &mut self.rotation,
            "opacity" => &mut self.opacity,
            "blur" => &mut self.blur,
            "wipe" => &mut self.wipe,
            "iris" => &mut self.iris,
            _ => return None,
        })
    }
    fn combine(&mut self, o: &Pose) {
        self.x += o.x;
        self.y += o.y;
        self.scale *= o.scale;
        self.scale_x *= o.scale_x;
        self.scale_y *= o.scale_y;
        self.rotation += o.rotation;
        self.opacity *= o.opacity;
        self.blur += o.blur;
        if o.wipe < self.wipe {
            self.wipe = o.wipe;
            self.wipe_angle = o.wipe_angle;
        }
        self.iris = self.iris.min(o.iris);
    }
}

/// Evaluates one preset. `x` runs from 0 to 1.
pub fn preset(a: &Animation, x: f64) -> Pose {
    let mut out = Pose::default();
    let built_in = ANIMATIONS.get(&a.preset);
    let Some(props) = a.props.as_ref().or(built_in.map(|d| &d.props)) else { return out };
    let x = match &a.ease {
        Some(e) => ease(e, x),
        None => x,
    };
    for (k, p) in props {
        if p.len() < 2 {
            continue;
        }
        let v = points(p, x, a.ease.is_some());
        let Some(slot) = out.get_mut(k) else { continue };
        *slot = match k.as_str() {
            "opacity" | "wipe" | "iris" => v.clamp(0.0, 1.0),
            _ => *slot + (v - *slot) * a.intensity,
        };
    }
    if a.direction != 0.0 {
        let (s, c) = a.direction.to_radians().sin_cos();
        (out.x, out.y) = (out.x * c - out.y * s, out.x * s + out.y * c);
    }
    out.wipe_angle = built_in.map_or(0.0, |d| d.wipe_angle) + a.direction;
    out
}

/// The combined pose of a clip's entrance, exit and loop at `t` from its start
pub fn pose(clip: &Clip, t: Ticks) -> Pose {
    let mut out = Pose::default();
    let a = &clip.animations;
    if let Some(e) = &a.enter
        && e.duration > 0
        && t < e.duration
    {
        out.combine(&preset(e, t as f64 / e.duration as f64));
    }
    if let Some(e) = &a.exit
        && e.duration > 0
        && t > clip.duration - e.duration
    {
        out.combine(&preset(e, (t - (clip.duration - e.duration)) as f64 / e.duration as f64));
    }
    if let Some(e) = &a.cycle
        && e.duration > 0
        && t >= 0
        && (e.repeat == 0 || t < e.duration * e.repeat as i64)
    {
        out.combine(&preset(e, (t % e.duration) as f64 / e.duration as f64));
    }
    out
}

/// Position in the source, in ticks from its start, for `t` from the start of the clip.
pub fn source_time(c: &Clip, t: Ticks) -> Ticks {
    if c.freeze {
        return c.source_in;
    }
    let used = consumed(c, t);
    if c.reversed { c.source_in + (consumed(c, c.duration) - used) } else { c.source_in + used }
}

/// Like `source_time`, for the picture shown from `t` on. Played backwards, that is the frame that ends there.
pub fn picture_time(c: &Clip, t: Ticks) -> Ticks {
    (source_time(c, t) - (c.reversed && !c.freeze) as Ticks).max(0)
}

/// How much source a clip has played after `t`
pub fn consumed(c: &Clip, t: Ticks) -> Ticks {
    if c.ramp.is_empty() || c.duration <= 0 {
        return (t as f64 * c.speed).round() as Ticks;
    }
    // Speed is linear between the points, so the integral of each piece is exact.
    let d = c.duration as f64;
    let x = t as f64 / d;
    let mut sum = 0.0;
    let mut piece = |x0: f64, s0: f64, x1: f64, s1: f64| {
        if x > x0 && x1 > x0 {
            let e = x.min(x1);
            let se = s0 + (s1 - s0) * (e - x0) / (x1 - x0);
            sum += (e - x0) * (s0 + se) / 2.0;
        }
    };
    let (a, z) = (c.ramp[0], c.ramp[c.ramp.len() - 1]);
    if x < 0.0 {
        return (t as f64 * a.speed * c.speed).round() as Ticks;
    }
    piece(0.0, a.speed, a.at, a.speed);
    for w in c.ramp.windows(2) {
        piece(w[0].at, w[0].speed, w[1].at, w[1].speed);
    }
    piece(z.at, z.speed, f64::MAX, z.speed);
    (sum * d * c.speed).round() as Ticks
}

/// Seconds from the start of the clip, as shaders use them
pub fn clock(t: Ticks) -> f32 {
    seconds(t) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::RampPoint;

    fn k(t: i64, v: f64, e: &str) -> Keyframe {
        Keyframe { t, v, e: Ease::Named(e.into()) }
    }

    #[test]
    fn easing_ends_are_exact() {
        for e in ["linear", "easeIn", "easeOut", "easeInOut", "bounce", "elastic", "step"] {
            let e = Ease::Named(e.into());
            assert!(ease(&e, 0.0).abs() < 1e-9 && (ease(&e, 1.0) - 1.0).abs() < 1e-9, "{e:?}");
        }
        let b = Ease::Bezier([0.25, 0.1, 0.25, 1.0]);
        assert!((ease(&b, 0.5) - 0.8024).abs() < 1e-3);
    }

    #[test]
    fn matches_the_shared_fixture() {
        let cases: Vec<(Ease, f64, f64)> = serde_json::from_str(include_str!("../../../tests/fixtures/easing.json")).unwrap();
        assert!(cases.len() > 20);
        for (e, x, y) in cases {
            assert!((ease(&e, x) - y).abs() < 1e-6, "{e:?} at {x}: {} instead of {y}", ease(&e, x));
        }
    }

    #[test]
    fn keyframes_hold_and_interpolate() {
        let l = [k(10, 1.0, "linear"), k(20, 3.0, "step"), k(30, 5.0, "linear")];
        let at = |t| keyframes(&l, t).unwrap();
        assert_eq!((at(0), at(15), at(20), at(29), at(30), at(99)), (1.0, 2.0, 3.0, 3.0, 5.0, 5.0));
        assert_eq!(keyframes(&[], 5), None);
    }

    #[test]
    fn speed_ramps_and_reversal() {
        let mut c = Clip { duration: 1000, source_in: 500, speed: 2.0, ..Default::default() };
        assert_eq!(source_time(&c, 100), 700);
        c.reversed = true;
        assert_eq!((source_time(&c, 0), source_time(&c, 1000)), (2500, 500));
        c.reversed = false;
        c.speed = 1.0;
        c.ramp = vec![RampPoint { at: 0.0, speed: 1.0 }, RampPoint { at: 1.0, speed: 3.0 }];
        assert_eq!(consumed(&c, 1000), 2000);
        assert_eq!(consumed(&c, 500), 750);
        let mut last = -1;
        for t in 0..=1000 {
            assert!(consumed(&c, t) >= last);
            last = consumed(&c, t);
        }
        c.freeze = true;
        assert_eq!(source_time(&c, 700), 500);
    }

    #[test]
    fn presets_rest_outside_their_range() {
        for d in ANIMATIONS.values() {
            let a = Animation { preset: d.id.clone(), duration: 100, ..Default::default() };
            let mut c = Clip { duration: 1000, ..Default::default() };
            match d.category.as_str() {
                "in" => c.animations.enter = Some(a),
                "out" => c.animations.exit = Some(a),
                _ => c.animations.cycle = Some(Animation { repeat: 1, ..a }),
            }
            assert_eq!(pose(&c, 500), Pose::default(), "{}", d.id);
        }
    }
}
