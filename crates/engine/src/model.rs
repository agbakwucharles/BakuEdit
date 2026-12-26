//! The project document. `docs/PROJECT_FORMAT.md` describes it and `src/types/project.ts` mirrors it.

use crate::{
    error::{Result, invalid},
    time::{Rate, Ticks},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const FORMAT: &str = "bakuedit";
pub const VERSION: u32 = 1;

macro_rules! model {
    ($(#[$m:meta])* $name:ident { $($body:tt)* }) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", default)]
        pub struct $name { $($body)* }
    };
}
macro_rules! choice {
    ($name:ident { $first:ident $(, $rest:ident)* $(,)? }) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name { #[default] $first $(, $rest)* }
    };
}

model! {
    #[derive(Default)]
    Project {
        pub format: String,
        pub version: u32,
        pub id: String,
        pub name: String,
        pub created_at: String,
        pub modified_at: String,
        pub settings: Settings,
        pub media: Vec<Media>,
        pub sequences: Vec<Sequence>,
        pub root: String,
        /// Where the project came from, for example a template, with its author and license
        #[serde(skip_serializing_if = "Option::is_none")]
        pub origin: Option<Origin>,
    }
}
model! {
    #[derive(Default)]
    Origin { pub template: String, pub name: String, pub author: String, pub license: String }
}
model! {
    Settings { pub width: u32, pub height: u32, pub fps: Rate, pub background: String, pub master_volume: f64, pub limiter: bool }
}
impl Default for Settings {
    fn default() -> Self {
        Settings { width: 1920, height: 1080, fps: Rate::default(), background: "#000000".into(), master_volume: 1.0, limiter: true }
    }
}

choice!(MediaKind { Video, Audio, Image, Svg });

model! {
    #[derive(Default)]
    Media {
        pub id: String,
        pub name: String,
        pub kind: MediaKind,
        /// Absolute path on this computer
        pub path: String,
        /// Path from the project file, with `/` separators. It is tried first, so a moved folder still opens.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub rel_path: Option<String>,
        pub size: u64,
        /// SHA-256 of the size and of samples of the content. Finds duplicates and checks relinked files.
        pub fingerprint: String,
        pub duration: Ticks,
        pub width: u32,
        pub height: u32,
        pub fps: Rate,
        pub has_video: bool,
        pub has_audio: bool,
        pub has_alpha: bool,
        pub channels: u32,
        pub sample_rate: u32,
        pub video_codec: String,
        pub audio_codec: String,
        /// Matrix, range and transfer as FFprobe reports them
        pub color: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub proxy: Option<String>,
        /// Set when the media came from the asset library
        #[serde(skip_serializing_if = "Option::is_none")]
        pub asset: Option<AssetRef>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub beats: Vec<Ticks>,
        /// Set in templates: a slot that the user fills with their own media
        #[serde(skip_serializing_if = "Option::is_none")]
        pub placeholder: Option<String>,
    }
}
model! {
    #[derive(Default)]
    AssetRef { pub id: String, pub pack: String, pub sha256: String, pub license: String, pub author: String, pub attribution: String, pub redistribution: bool }
}

model! {
    #[derive(Default)]
    Sequence {
        pub id: String,
        pub name: String,
        /// Bottom track first
        pub tracks: Vec<Track>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub markers: Vec<Marker>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub in_point: Option<Ticks>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub out_point: Option<Ticks>,
    }
}
model! {
    #[derive(Default)]
    Marker { pub id: String, pub time: Ticks, pub label: String, pub color: String }
}
choice!(TrackKind { Video, Audio, Text, Caption, Overlay, Adjustment });
model! {
    Track {
        pub id: String,
        pub kind: TrackKind,
        pub name: String,
        pub locked: bool,
        pub muted: bool,
        pub solo: bool,
        pub hidden: bool,
        pub height: f64,
        pub volume: f64,
        pub pan: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub duck: Option<Duck>,
        pub clips: Vec<Clip>,
    }
}
impl Default for Track {
    fn default() -> Self {
        Track {
            id: String::new(),
            kind: TrackKind::Video,
            name: String::new(),
            locked: false,
            muted: false,
            solo: false,
            hidden: false,
            height: 56.0,
            volume: 1.0,
            pan: 0.0,
            duck: None,
            clips: vec![],
        }
    }
}
model! {
    /// Lowers this track while another one is audible.
    Duck { pub source: String, pub threshold_db: f64, pub amount_db: f64, pub attack: f64, pub release: f64 }
}
impl Default for Duck {
    fn default() -> Self {
        Duck { source: String::new(), threshold_db: -35.0, amount_db: 12.0, attack: 0.08, release: 0.4 }
    }
}

choice!(ClipKind { Media, Text, Caption, Shape, Solid, Adjustment, Sequence });
choice!(Blend {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Add,
    Subtract
});

model! {
    Clip {
        pub id: String,
        pub name: String,
        pub kind: ClipKind,
        pub start: Ticks,
        pub duration: Ticks,
        pub disabled: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub group: Option<String>,
        /// Clips with the same link are the picture and the sound of one recording.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub link: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub media: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub sequence: Option<String>,
        /// Position in the source at the start of the clip. For a reversed clip it is the lowest position used.
        pub source_in: Ticks,
        pub speed: f64,
        pub reversed: bool,
        pub freeze: bool,
        pub preserve_pitch: bool,
        /// Speed over the length of the clip. Multiplies `speed`.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub ramp: Vec<RampPoint>,
        pub transform: Transform,
        pub blend: Blend,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub backdrop: Option<Backdrop>,
        /// Parameter path to keyframes. Times count from the start of the clip.
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub keyframes: BTreeMap<String, Vec<Keyframe>>,
        pub animations: Animations,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub effects: Vec<Effect>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub grade: Option<Grade>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub masks: Vec<Mask>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub chroma: Option<Chroma>,
        /// Local subject segmentation
        #[serde(skip_serializing_if = "Option::is_none")]
        pub cutout: Option<Cutout>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub text: Option<Text>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub shape: Option<Shape>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub color: Option<String>,
        /// Transition from the previous clip, or from nothing, into this one
        #[serde(skip_serializing_if = "Option::is_none")]
        pub transition_in: Option<Transition>,
        /// Transition into nothing. Ignored while the next clip touches this one and has its own.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub transition_out: Option<Transition>,
        pub audio: AudioProps,
        /// Set in templates: the name of the field a user edits
        #[serde(skip_serializing_if = "Option::is_none")]
        pub field: Option<String>,
    }
}
impl Default for Clip {
    fn default() -> Self {
        Clip {
            id: String::new(),
            name: String::new(),
            kind: ClipKind::Media,
            start: 0,
            duration: 0,
            disabled: false,
            group: None,
            link: None,
            media: None,
            sequence: None,
            source_in: 0,
            speed: 1.0,
            reversed: false,
            freeze: false,
            preserve_pitch: true,
            ramp: vec![],
            transform: Transform::default(),
            blend: Blend::Normal,
            backdrop: None,
            keyframes: BTreeMap::new(),
            animations: Animations::default(),
            effects: vec![],
            grade: None,
            masks: vec![],
            chroma: None,
            cutout: None,
            text: None,
            shape: None,
            color: None,
            transition_in: None,
            transition_out: None,
            audio: AudioProps::default(),
            field: None,
        }
    }
}
impl Clip {
    pub fn end(&self) -> Ticks {
        self.start + self.duration
    }
}

model! {
    #[derive(Copy)]
    RampPoint {
        /// 0 to 1 along the clip
        pub at: f64,
        pub speed: f64,
    }
}
impl Default for RampPoint {
    fn default() -> Self {
        RampPoint { at: 0.0, speed: 1.0 }
    }
}

choice!(Fit { Contain, Cover, Stretch, None });
model! {
    Transform {
        /// Offset of the center as a share of the canvas width and height
        pub x: f64,
        pub y: f64,
        pub scale: f64,
        pub scale_x: f64,
        pub scale_y: f64,
        /// Degrees, clockwise
        pub rotation: f64,
        /// Point that scaling and rotation keep in place, as a share of the layer. 0.5 is the middle.
        pub anchor_x: f64,
        pub anchor_y: f64,
        pub opacity: f64,
        pub flip_h: bool,
        pub flip_v: bool,
        pub crop_l: f64,
        pub crop_t: f64,
        pub crop_r: f64,
        pub crop_b: f64,
        /// Corner offsets for perspective, as shares of the layer: top left, top right, bottom right, bottom left
        #[serde(skip_serializing_if = "Option::is_none")]
        pub corners: Option<[f64; 8]>,
        pub fit: Fit,
    }
}
impl Default for Transform {
    fn default() -> Self {
        Transform {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            anchor_x: 0.5,
            anchor_y: 0.5,
            opacity: 1.0,
            flip_h: false,
            flip_v: false,
            crop_l: 0.0,
            crop_t: 0.0,
            crop_r: 0.0,
            crop_b: 0.0,
            corners: None,
            fit: Fit::Contain,
        }
    }
}
model! {
    /// Fills the canvas behind a clip that does not cover it.
    Backdrop { pub kind: BackdropKind, pub amount: f64, pub color: String }
}
impl Default for Backdrop {
    fn default() -> Self {
        Backdrop { kind: BackdropKind::Blur, amount: 40.0, color: "#000000".into() }
    }
}
choice!(BackdropKind { Blur, Color });

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Ease {
    Named(String),
    Bezier([f64; 4]),
}
impl Default for Ease {
    fn default() -> Self {
        Ease::Named("linear".into())
    }
}
model! {
    #[derive(Default)]
    Keyframe {
        pub t: Ticks,
        pub v: f64,
        /// How the value travels from this keyframe to the next one
        pub e: Ease,
    }
}

model! {
    #[derive(Default)]
    Animations {
        #[serde(rename = "in", skip_serializing_if = "Option::is_none")]
        pub enter: Option<Animation>,
        #[serde(rename = "out", skip_serializing_if = "Option::is_none")]
        pub exit: Option<Animation>,
        #[serde(rename = "loop", skip_serializing_if = "Option::is_none")]
        pub cycle: Option<Animation>,
    }
}
model! {
    Animation {
        pub preset: String,
        pub duration: Ticks,
        pub intensity: f64,
        /// Degrees that turn the movement of the preset
        pub direction: f64,
        /// Replaces the easing of the preset
        #[serde(skip_serializing_if = "Option::is_none")]
        pub ease: Option<Ease>,
        /// Cycles of a loop. 0 repeats to the end of the clip.
        pub repeat: u32,
        /// The curves themselves, for presets that are not built in, so that a project never depends on a library
        #[serde(skip_serializing_if = "Option::is_none")]
        pub props: Option<crate::defs::Props>,
    }
}
impl Default for Animation {
    fn default() -> Self {
        Animation { preset: String::new(), duration: 0, intensity: 1.0, direction: 0.0, ease: None, repeat: 0, props: None }
    }
}

model! {
    Effect { pub id: String, pub kind: String, pub enabled: bool, pub params: BTreeMap<String, f64> }
}
impl Default for Effect {
    fn default() -> Self {
        Effect { id: String::new(), kind: String::new(), enabled: true, params: BTreeMap::new() }
    }
}
model! {
    Grade {
        /// Named amounts, neutral at 0. `defs::GRADE` lists them. They add to those of the filter.
        pub values: BTreeMap<String, f64>,
        /// Points from 0 to 1 for the master, red, green and blue curves
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub curves: BTreeMap<String, Vec<[f64; 2]>>,
        /// Path of a `.cube` file
        #[serde(skip_serializing_if = "Option::is_none")]
        pub lut: Option<String>,
        pub lut_amount: f64,
        /// A built-in look and its strength from 0 to 1
        #[serde(skip_serializing_if = "Option::is_none")]
        pub filter: Option<String>,
        pub filter_amount: f64,
    }
}
impl Default for Grade {
    fn default() -> Self {
        Grade { values: BTreeMap::new(), curves: BTreeMap::new(), lut: None, lut_amount: 1.0, filter: None, filter_amount: 1.0 }
    }
}
choice!(MaskKind { Rectangle, Ellipse, Polygon });
model! {
    Mask {
        pub id: String,
        pub kind: MaskKind,
        pub invert: bool,
        pub feather: f64,
        /// Center and size as shares of the layer
        pub x: f64,
        pub y: f64,
        pub w: f64,
        pub h: f64,
        pub rotation: f64,
        pub points: Vec<[f64; 2]>,
    }
}
impl Default for Mask {
    fn default() -> Self {
        Mask {
            id: String::new(),
            kind: MaskKind::Rectangle,
            invert: false,
            feather: 0.0,
            x: 0.5,
            y: 0.5,
            w: 0.5,
            h: 0.5,
            rotation: 0.0,
            points: vec![],
        }
    }
}
model! {
    Chroma { pub color: String, pub similarity: f64, pub smoothness: f64, pub spill: f64 }
}
impl Default for Chroma {
    fn default() -> Self {
        Chroma { color: "#00ff00".into(), similarity: 0.35, smoothness: 0.12, spill: 0.5 }
    }
}
model! {
    #[derive(Default)]
    Cutout {
        /// Folder with the finished masks of this media
        pub cache: String,
        /// Moves the edge inwards (negative) or outwards
        pub grow: f64,
        pub feather: f64,
    }
}
model! {
    Transition {
        pub kind: String,
        pub duration: Ticks,
        pub ease: Ease,
        pub params: BTreeMap<String, f64>,
    }
}
impl Default for Transition {
    fn default() -> Self {
        Transition { kind: "crossDissolve".into(), duration: 0, ease: Ease::default(), params: BTreeMap::new() }
    }
}

choice!(Align { Center, Left, Right });
choice!(VAlign { Middle, Top, Bottom });
model! {
    Text {
        pub content: String,
        pub font: String,
        pub weight: u32,
        pub italic: bool,
        /// Share of the canvas height
        pub size: f64,
        pub color: String,
        /// Second color of a gradient that starts with `color`
        #[serde(skip_serializing_if = "Option::is_none")]
        pub gradient: Option<String>,
        pub gradient_angle: f64,
        pub outline_color: String,
        /// Share of the font size
        pub outline: f64,
        pub shadow_color: String,
        pub shadow: f64,
        pub shadow_x: f64,
        pub shadow_y: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub background: Option<String>,
        pub padding: f64,
        pub radius: f64,
        /// Bar beside or under the background, as used by lower thirds
        #[serde(skip_serializing_if = "Option::is_none")]
        pub accent: Option<String>,
        pub accent_side: AccentSide,
        pub letter_spacing: f64,
        pub line_height: f64,
        pub align: Align,
        pub valign: VAlign,
        /// Width of the text box as a share of the canvas width
        pub width: f64,
        pub uppercase: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub reveal: Option<Reveal>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub highlight: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub highlight_background: Option<String>,
        /// Start of each word from the start of the clip. Without it, words are spread evenly.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub words: Vec<Ticks>,
    }
}
choice!(AccentSide { Left, Right, Top, Bottom });
impl Default for Text {
    fn default() -> Self {
        Text {
            content: "Text".into(),
            font: "Inter".into(),
            weight: 700,
            italic: false,
            size: 0.08,
            color: "#ffffff".into(),
            gradient: None,
            gradient_angle: 90.0,
            outline_color: "#000000".into(),
            outline: 0.0,
            shadow_color: "#000000b0".into(),
            shadow: 0.0,
            shadow_x: 0.0,
            shadow_y: 0.05,
            background: None,
            padding: 0.35,
            radius: 0.15,
            accent: None,
            accent_side: AccentSide::Left,
            letter_spacing: 0.0,
            line_height: 1.2,
            align: Align::Center,
            valign: VAlign::Middle,
            width: 0.8,
            uppercase: false,
            reveal: None,
            highlight: None,
            highlight_background: None,
            words: vec![],
        }
    }
}
choice!(Unit { Char, Word, Line });
model! {
    /// Animates the parts of a text one after the other.
    Reveal {
        pub unit: Unit,
        pub style: String,
        /// Time that one part takes
        pub duration: Ticks,
        /// Delay from one part to the next
        pub stagger: Ticks,
        /// Also plays backwards at the end of the clip
        pub exit: bool,
    }
}
impl Default for Reveal {
    fn default() -> Self {
        Reveal { unit: Unit::Word, style: "rise".into(), duration: 211_680_000, stagger: 56_448_000, exit: false }
    }
}

choice!(ShapeKind { Rectangle, Ellipse, Triangle, Star, Polygon, Line, Arrow, Heart, Ring, Bubble });
model! {
    Shape {
        pub kind: ShapeKind,
        /// Shares of the canvas height, so that a square stays square
        pub w: f64,
        pub h: f64,
        pub fill: Option<String>,
        pub fill2: Option<String>,
        pub angle: f64,
        pub stroke: Option<String>,
        pub stroke_width: f64,
        pub radius: f64,
        pub sides: u32,
    }
}
impl Default for Shape {
    fn default() -> Self {
        Shape {
            kind: ShapeKind::Rectangle,
            w: 0.3,
            h: 0.3,
            fill: Some("#ef2f2f".into()),
            fill2: None,
            angle: 90.0,
            stroke: None,
            stroke_width: 0.01,
            radius: 0.0,
            sides: 5,
        }
    }
}

model! {
    AudioProps {
        pub volume: f64,
        pub gain_db: f64,
        pub pan: f64,
        pub muted: bool,
        pub fade_in: Ticks,
        pub fade_out: Ticks,
        /// Semitones
        pub pitch: f64,
        /// Gains in dB for low, low mid, high mid and high
        pub eq: [f64; 4],
        /// 0 to 1
        pub denoise: f64,
        pub compress: f64,
        pub limit: bool,
        pub voice: bool,
    }
}
impl Default for AudioProps {
    fn default() -> Self {
        AudioProps {
            volume: 1.0,
            gain_db: 0.0,
            pan: 0.0,
            muted: false,
            fade_in: 0,
            fade_out: 0,
            pitch: 0.0,
            eq: [0.0; 4],
            denoise: 0.0,
            compress: 0.0,
            limit: false,
            voice: false,
        }
    }
}

impl Project {
    /// Reads a project of any supported version and checks it.
    pub fn parse(json: &str) -> Result<Project> {
        let v: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value(v)
    }

    pub fn from_value(mut v: serde_json::Value) -> Result<Project> {
        if v.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
            return invalid("This is not a BakuEdit project.");
        }
        let version = v.get("version").and_then(|n| n.as_u64()).unwrap_or(0) as u32;
        if version == 0 || version > VERSION {
            return invalid(format!(
                "The project uses format version {version}. This BakuEdit reads versions up to {VERSION}. Install a newer release to open it."
            ));
        }
        for from in version..VERSION {
            migrate(&mut v, from);
        }
        v["version"] = VERSION.into();
        let p: Project = serde_json::from_value(v)?;
        p.validate()?;
        Ok(p)
    }

    pub fn sequence(&self, id: &str) -> Option<&Sequence> {
        self.sequences.iter().find(|s| s.id == id)
    }
    pub fn root_sequence(&self) -> Result<&Sequence> {
        self.sequence(&self.root).ok_or_else(|| crate::error::Error::Invalid("The project has no main sequence.".into()))
    }
    pub fn media_by_id(&self, id: &str) -> Option<&Media> {
        self.media.iter().find(|m| m.id == id)
    }

    /// Rejects documents that the engine could not render: broken references, overlaps, wild numbers and loops.
    pub fn validate(&self) -> Result<()> {
        let s = &self.settings;
        if !(16..=8192).contains(&s.width) || !(16..=8192).contains(&s.height) {
            return invalid("The canvas must measure between 16 and 8192 pixels on each side.");
        }
        if !s.fps.is_valid() {
            return invalid("The frame rate is not valid.");
        }
        let media: HashSet<&str> = self.media.iter().map(|m| m.id.as_str()).collect();
        if media.len() != self.media.len() {
            return invalid("Two media entries share one identifier.");
        }
        let by_id: HashMap<&str, &Sequence> = self.sequences.iter().map(|q| (q.id.as_str(), q)).collect();
        if by_id.len() != self.sequences.len() || !by_id.contains_key(self.root.as_str()) {
            return invalid("The sequences of the project are inconsistent.");
        }
        let mut clips = HashSet::new();
        for q in &self.sequences {
            for t in &q.tracks {
                let mut spans: Vec<(Ticks, Ticks)> = vec![];
                for c in &t.clips {
                    if !clips.insert(&c.id) {
                        return invalid(format!("Two clips share the identifier {}.", c.id));
                    }
                    if c.duration <= 0 || c.start < 0 || c.source_in < 0 || c.end() > 60 * 60 * 100 * crate::time::TICKS_PER_SECOND {
                        return invalid(format!("Clip “{}” has an impossible position or length.", c.name));
                    }
                    let numbers =
                        [c.speed, c.transform.x, c.transform.y, c.transform.scale, c.transform.rotation, c.audio.volume, c.audio.gain_db];
                    if numbers.iter().any(|n| !n.is_finite()) || !(0.01..=100.0).contains(&c.speed) {
                        return invalid(format!("Clip “{}” has an impossible speed or placement.", c.name));
                    }
                    if c.ramp.iter().any(|r| !(0.01..=100.0).contains(&r.speed) || !(0.0..=1.0).contains(&r.at))
                        || !c.ramp.is_sorted_by(|a, b| a.at <= b.at)
                    {
                        return invalid(format!("Clip “{}” has a broken speed ramp.", c.name));
                    }
                    if c.keyframes.values().any(|k| !k.is_sorted_by(|a, b| a.t < b.t)) {
                        return invalid(format!("Clip “{}” has keyframes out of order.", c.name));
                    }
                    match c.kind {
                        ClipKind::Media if !c.media.as_deref().is_some_and(|m| media.contains(m)) => {
                            return invalid(format!("Clip “{}” refers to media that the project does not list.", c.name));
                        }
                        ClipKind::Sequence if !c.sequence.as_deref().is_some_and(|m| by_id.contains_key(m)) => {
                            return invalid(format!("Clip “{}” refers to a missing sequence.", c.name));
                        }
                        _ => {}
                    }
                    spans.push((c.start, c.end()));
                }
                spans.sort_unstable();
                if spans.windows(2).any(|w| w[0].1 > w[1].0) {
                    return invalid(format!("Clips overlap on track “{}”.", t.name));
                }
            }
        }
        fn walk<'a>(id: &'a str, by_id: &HashMap<&'a str, &'a Sequence>, open: &mut Vec<&'a str>, done: &mut HashSet<&'a str>) -> bool {
            if open.contains(&id) || open.len() > 16 {
                return false;
            }
            if !done.insert(id) {
                return true;
            }
            open.push(id);
            let ok = by_id[id]
                .tracks
                .iter()
                .flat_map(|t| &t.clips)
                .filter_map(|c| c.sequence.as_deref())
                .all(|n| !by_id.contains_key(n) || walk(n, by_id, open, done));
            open.pop();
            ok
        }
        let mut done = HashSet::new();
        for q in &self.sequences {
            if !walk(&q.id, &by_id, &mut vec![], &mut done) {
                return invalid("A compound clip contains itself.");
            }
        }
        Ok(())
    }
}

/// Changes a document of version `from` into the next one. Version 1 is the first, so nothing is needed yet.
fn migrate(_v: &mut serde_json::Value, _from: u32) {}

impl Sequence {
    pub fn duration(&self) -> Ticks {
        self.tracks.iter().flat_map(|t| &t.clips).map(Clip::end).max().unwrap_or(0)
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa` to straight RGBA from 0 to 1. Anything else is opaque black.
pub fn color(s: &str) -> [f32; 4] {
    let h = s.trim_start_matches('#');
    if !h.is_ascii() {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let byte = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0) as f32 / 255.0;
    match h.len() {
        3 => {
            let d = |i: usize| h.get(i..i + 1).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0) as f32 / 15.0;
            [d(0), d(1), d(2), 1.0]
        }
        6 => [byte(0), byte(2), byte(4), 1.0],
        8 => [byte(0), byte(2), byte(4), byte(6)],
        _ => [0.0, 0.0, 0.0, 1.0],
    }
}
