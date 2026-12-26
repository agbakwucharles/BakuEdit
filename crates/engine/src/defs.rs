//! Built-in effects, transitions, animations, filters and text styles.
//!
//! They live in `presets/*.json`. The interface reads the same files, so both sides always agree.

use crate::model::Ease;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    sync::LazyLock,
};

pub const ANIMATIONS_JSON: &str = include_str!("../../../presets/animations.json");
pub const TRANSITIONS_JSON: &str = include_str!("../../../presets/transitions.json");
pub const EFFECTS_JSON: &str = include_str!("../../../presets/effects.json");
pub const FILTERS_JSON: &str = include_str!("../../../presets/filters.json");
pub const TEXT_JSON: &str = include_str!("../../../presets/text.json");

/// Every named amount of a color grade
pub const GRADE: [&str; 18] = [
    "brightness",
    "contrast",
    "exposure",
    "saturation",
    "vibrance",
    "temperature",
    "tint",
    "highlights",
    "shadows",
    "gamma",
    "fade",
    "sepia",
    "red",
    "green",
    "blue",
    "vignette",
    "hue",
    "sharpness",
];

#[derive(Clone, Debug, Deserialize)]
pub struct Param {
    pub key: String,
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ShaderDef {
    pub id: String,
    pub name: String,
    pub shader: String,
    #[serde(default = "one")]
    pub passes: u32,
    pub params: Vec<Param>,
}
fn one() -> u32 {
    1
}
impl ShaderDef {
    /// Values in the order of the definition, limited to its range
    pub fn values(&self, given: impl Fn(&str) -> Option<f64>) -> Vec<f32> {
        self.params.iter().map(|p| given(&p.key).filter(|v| v.is_finite()).unwrap_or(p.default).clamp(p.min, p.max) as f32).collect()
    }
}

/// `[time, value]` or `[time, value, easing]`
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub t: f64,
    pub v: f64,
    pub e: Ease,
}
impl<'de> Deserialize<'de> for Point {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Full(f64, f64, Ease),
            Short(f64, f64),
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Full(t, v, e) => Point { t, v, e },
            Raw::Short(t, v) => Point { t, v, e: Ease::default() },
        })
    }
}
impl Serialize for Point {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (self.t, self.v, &self.e).serialize(s)
    }
}

pub type Props = BTreeMap<String, Vec<Point>>;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationDef {
    pub id: String,
    pub name: String,
    pub category: String,
    pub duration: f64,
    #[serde(default)]
    pub wipe_angle: f64,
    pub props: Props,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FilterDef {
    pub id: String,
    pub name: String,
    pub values: BTreeMap<String, f64>,
    #[serde(default)]
    pub curves: BTreeMap<String, Vec<[f64; 2]>>,
}

macro_rules! table {
    ($name:ident, $t:ty, $src:ident) => {
        pub static $name: LazyLock<HashMap<String, $t>> = LazyLock::new(|| {
            let list: Vec<$t> = serde_json::from_str($src).expect(stringify!($src));
            list.into_iter().map(|d| (d.id.clone(), d)).collect()
        });
    };
}
table!(ANIMATIONS, AnimationDef, ANIMATIONS_JSON);
table!(TRANSITIONS, ShaderDef, TRANSITIONS_JSON);
table!(EFFECTS, ShaderDef, EFFECTS_JSON);
table!(FILTERS, FilterDef, FILTERS_JSON);

#[derive(Clone, Debug, Deserialize)]
pub struct Sticker {
    pub id: String,
    pub name: String,
    pub svg: String,
}
pub static STICKERS: LazyLock<Vec<Sticker>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../presets/stickers.json")).expect("stickers"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_are_complete() {
        let count = |c: &str| ANIMATIONS.values().filter(|a| a.category == c).count();
        assert!(ANIMATIONS.len() >= 40 && count("in") >= 14 && count("out") >= 12 && count("loop") >= 14);
        assert!(TRANSITIONS.len() >= 25);
        assert!(EFFECTS.len() >= 22);
        assert!(FILTERS.len() >= 20);
        let text: Vec<serde_json::Value> = serde_json::from_str(TEXT_JSON).unwrap();
        assert!(text.len() >= 25);
        assert!(STICKERS.len() >= 30);
        for s in STICKERS.iter() {
            assert!(s.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') && !s.name.is_empty(), "{}", s.id);
            let f = tempfile::NamedTempFile::with_suffix(".svg").unwrap();
            std::fs::write(f.path(), &s.svg).unwrap();
            let p = crate::shape::render_svg(f.path(), 64, 64).unwrap();
            assert!(p.data.chunks(4).filter(|c| c[3] > 0).count() > 100, "{} is empty", s.id);
        }
        for f in FILTERS.values() {
            for k in f.values.keys() {
                assert!(GRADE.contains(&k.as_str()), "{} uses the unknown amount {k}", f.id);
            }
        }
        for a in ANIMATIONS.values() {
            assert!(a.duration > 0.0);
            for (k, p) in &a.props {
                assert!(crate::anim::Pose::default().get_mut(k).is_some(), "{}: {k}", a.id);
                assert!(p.first().unwrap().t == 0.0 && p.last().unwrap().t == 1.0 && p.is_sorted_by(|a, b| a.t < b.t), "{}: {k}", a.id);
                // Entrances end where the clip rests, exits begin there.
                let rest = *crate::anim::Pose::default().get_mut(k).unwrap();
                if a.category == "in" {
                    assert_eq!(p.last().unwrap().v, rest, "{}: {k}", a.id);
                } else if a.category == "out" {
                    assert_eq!(p[0].v, rest, "{}: {k}", a.id);
                } else {
                    assert_eq!(p[0].v % 360.0, p.last().unwrap().v % 360.0, "{}: {k} jumps when the loop restarts", a.id);
                }
            }
        }
        for s in EFFECTS.values().chain(TRANSITIONS.values()) {
            assert!(s.params.iter().all(|p| p.min < p.max && p.default >= p.min && p.default <= p.max), "{}", s.id);
        }
    }
}
