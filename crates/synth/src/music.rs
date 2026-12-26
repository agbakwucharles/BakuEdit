//! Composes instrumental tracks: harmony, a theme that develops, drums, bass and an arrangement with sections.
//! Progressions are common chord sequences. Themes come from a random generator, not from existing songs.

use crate::{
    dsp::*,
    inst::{Drum, Inst, drum, note},
};
use std::collections::HashMap;

pub struct Style {
    pub category: &'static str,
    pub moods: &'static [&'static str],
    pub bpm: (f32, f32),
    pub minor: bool,
    /// Scale degrees from 0, one chord per bar
    pub chords: &'static [[usize; 4]],
    pub harmony: &'static [Inst],
    pub comp: &'static [Comp],
    pub lead: &'static [Inst],
    pub bass: &'static [Inst],
    pub line: &'static [Bass],
    pub arp: &'static [Inst],
    pub beat: &'static [Beat],
    pub swing: f32,
    pub room: f32,
    pub names: &'static [&'static str],
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Comp {
    Hold,
    Quarters,
    Offbeat,
    Broken,
    Strum,
    Stabs,
    Chug,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bass {
    None,
    Root,
    Pulse,
    Walk,
    Octave,
    Synco,
    Long,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Beat {
    None,
    BoomBap,
    Trap,
    House,
    Break,
    Rock,
    Pop,
    Soft,
    Epic,
    Clock,
    Folk,
    Brushes,
}
use Bass::*;
use Beat::*;
use Comp::*;
use Inst::*;

macro_rules! style {
    ($cat:expr, $moods:expr, $bpm:expr, $minor:expr, $chords:expr, $harm:expr, $comp:expr, $lead:expr, $bass:expr, $line:expr, $arp:expr, $beat:expr, $swing:expr, $room:expr, $names:expr) => {
        Style {
            category: $cat,
            moods: &$moods,
            bpm: $bpm,
            minor: $minor,
            chords: &$chords,
            harmony: &$harm,
            comp: &$comp,
            lead: &$lead,
            bass: &$bass,
            line: &$line,
            arp: &$arp,
            beat: &$beat,
            swing: $swing,
            room: $room,
            names: &$names,
        }
    };
}
pub const STYLES: [Style; 18] = [
    style!(
        "Cinematic",
        ["epic", "dramatic", "powerful"],
        (76.0, 100.0),
        true,
        [[0, 5, 2, 6], [0, 3, 5, 4], [0, 6, 5, 6], [0, 2, 3, 5]],
        [Strings, Choir, Brass],
        [Hold, Chug],
        [Brass, Strings, Cello],
        [Cello, SubBass],
        [Long, Pulse],
        [Strings, Piano],
        [Epic],
        0.0,
        3.2,
        ["Iron Horizon", "The Last Ascent", "Ember Throne", "Storm Over Aldermoor", "Hollow Crown", "Thousand Sails"]
    ),
    style!(
        "Hip-hop",
        ["confident", "cool", "gritty"],
        (82.0, 146.0),
        true,
        [[0, 5, 3, 4], [0, 0, 5, 6], [0, 3, 0, 4], [5, 4, 0, 0]],
        [Rhodes, Piano, Strings],
        [Broken, Stabs, Hold],
        [Bell, Flute, Pluck],
        [SubBass],
        [Synco, Root],
        [Bell, Marimba],
        [Trap, BoomBap],
        0.08,
        1.0,
        ["Concrete Bloom", "Late Shift", "Copper Chain", "Corner Seat", "Night Receipts", "Two Trains"]
    ),
    style!(
        "Electronic",
        ["energetic", "bright", "driving"],
        (120.0, 130.0),
        true,
        [[5, 6, 0, 0], [0, 5, 2, 6], [0, 2, 6, 3], [3, 5, 0, 6]],
        [Super, Pad],
        [Offbeat, Stabs, Hold],
        [Super, Lead, Pluck],
        [SynthBass, Acid],
        [Octave, Synco],
        [Pluck],
        [House, Break],
        0.0,
        1.8,
        ["Voltage Garden", "Prism Line", "After the Signal", "Neon Tides", "Parallel Lights", "Kinetic Bloom"]
    ),
    style!(
        "Ambient",
        ["calm", "dreamy", "floating"],
        (58.0, 72.0),
        false,
        [[0, 4, 5, 3], [0, 2, 3, 3], [3, 0, 4, 5], [0, 5, 1, 3]],
        [Pad, Glass, Choir],
        [Hold],
        [Glass, Bell, Piano],
        [SubBass],
        [Long, Bass::None],
        [Glass, Bell],
        [Beat::None],
        0.0,
        5.5,
        ["Slow Weather", "Salt Lamp", "Drift Glass", "Above the Fog", "Paper Moons", "Still Water, Far Light"]
    ),
    style!(
        "Lo-fi",
        ["relaxed", "nostalgic", "cozy"],
        (70.0, 86.0),
        false,
        [[1, 4, 0, 5], [3, 2, 1, 0], [0, 5, 1, 4], [3, 4, 2, 5]],
        [Rhodes, Piano, Guitar],
        [Broken, Quarters, Hold],
        [Piano, Flute, Rhodes],
        [PickBass, SubBass],
        [Root, Synco],
        [Rhodes, Muted],
        [BoomBap, Brushes],
        0.14,
        1.2,
        ["Rain on the Awning", "Second Cup", "Window Seat", "Quiet Commute", "Library Hours", "Orange Peel"]
    ),
    style!(
        "Fitness and motivation",
        ["powerful", "energetic", "aggressive"],
        (124.0, 150.0),
        true,
        [[0, 0, 5, 6], [0, 5, 6, 0], [0, 3, 5, 6], [0, 6, 5, 4]],
        [Power, Super, Brass],
        [Stabs, Chug, Offbeat],
        [Brass, Lead, Super],
        [SynthBass, Acid],
        [Octave, Pulse],
        [Pluck, Lead],
        [Rock, House, Trap],
        0.0,
        1.2,
        ["One More Set", "Iron Hour", "Personal Best", "No Days Off", "Heavy Weather", "Redline Heart"]
    ),
    style!(
        "Corporate",
        ["positive", "professional", "optimistic"],
        (104.0, 122.0),
        false,
        [[0, 4, 5, 3], [0, 3, 5, 4], [3, 0, 4, 5], [0, 5, 3, 4]],
        [Piano, Muted, Pad],
        [Quarters, Offbeat, Broken],
        [Piano, Marimba, Bell],
        [PickBass, SynthBass],
        [Pulse, Root],
        [Muted, Pluck, Marimba],
        [Pop, Soft],
        0.0,
        1.6,
        ["Clear Agenda", "Good Quarter", "Common Ground", "First Principles", "Open Office", "Steady Hands"]
    ),
    style!(
        "Acoustic",
        ["warm", "friendly", "organic"],
        (88.0, 116.0),
        false,
        [[0, 3, 0, 4], [0, 4, 5, 3], [0, 2, 3, 4], [5, 3, 0, 4]],
        [Guitar],
        [Strum, Broken],
        [Guitar, Flute, Piano],
        [PickBass],
        [Root, Walk],
        [Guitar],
        [Folk, Soft, Beat::None],
        0.03,
        1.4,
        ["Porch Light", "Mapleside", "Letters from Home", "Barefoot June", "Wooden Boats", "Honey and Thyme"]
    ),
    style!(
        "Rock",
        ["bold", "energetic", "raw"],
        (112.0, 148.0),
        true,
        [[0, 6, 5, 6], [0, 2, 6, 3], [0, 5, 2, 6], [0, 3, 6, 0]],
        [Power],
        [Chug, Strum, Hold],
        [Power, Lead, Organ],
        [PickBass],
        [Pulse, Root],
        [Organ],
        [Rock],
        0.0,
        1.1,
        ["Broken Speedometer", "Gravel Road", "Static and Chrome", "Loud Neighbors", "Rust Belt Radio", "Second Encore"]
    ),
    style!(
        "Upbeat",
        ["happy", "playful", "bright"],
        (112.0, 132.0),
        false,
        [[0, 5, 3, 4], [0, 3, 4, 3], [0, 4, 3, 4], [3, 4, 0, 5]],
        [Piano, Guitar, Organ],
        [Offbeat, Stabs, Strum],
        [Marimba, Flute, Bell],
        [PickBass, SynthBass],
        [Octave, Walk],
        [Marimba, Pluck],
        [Pop, House],
        0.04,
        1.0,
        ["Lemon Bicycle", "Hop, Skip", "Picnic Rules", "Polka Dot Sky", "Best Foot", "Sunday Parade"]
    ),
    style!(
        "Suspense",
        ["tense", "dark", "mysterious"],
        (68.0, 96.0),
        true,
        [[0, 0, 5, 4], [0, 1, 0, 6], [0, 5, 0, 1], [0, 3, 1, 4]],
        [Cello, Strings, Pad],
        [Hold, Chug],
        [Cello, Piano, Bell],
        [SubBass, Cello],
        [Pulse, Long],
        [Piano, Pluck],
        [Clock, Epic, Beat::None],
        0.0,
        3.6,
        ["The Third Door", "Cold Archive", "Someone Was Here", "Under the Floorboards", "Unmarked Van", "Seven Missed Calls"]
    ),
    style!(
        "Documentary",
        ["thoughtful", "curious", "serious"],
        (76.0, 98.0),
        true,
        [[0, 5, 2, 4], [0, 3, 5, 2], [0, 2, 5, 3], [5, 3, 0, 4]],
        [Piano, Strings, Pad],
        [Broken, Hold, Quarters],
        [Cello, Piano, Flute],
        [Cello, SubBass],
        [Long, Root],
        [Piano, Muted],
        [Soft, Clock, Beat::None],
        0.0,
        2.8,
        ["Field Notes", "Archive of Rivers", "What the Map Left Out", "Slow Migration", "Glass Laboratory", "The Long Study"]
    ),
    style!(
        "Technology",
        ["modern", "focused", "innovative"],
        (108.0, 126.0),
        true,
        [[0, 5, 3, 6], [0, 2, 5, 6], [5, 0, 6, 3], [0, 6, 3, 5]],
        [Pad, Pluck, Glass],
        [Hold, Offbeat],
        [Pluck, Bell, Lead],
        [SynthBass, SubBass],
        [Pulse, Synco],
        [Pluck, Square],
        [House, Break, Soft],
        0.0,
        1.9,
        ["Compile Time", "Soft Launch", "Latency Zero", "Blue Diode", "Logic Garden", "Vector Field"]
    ),
    style!(
        "Travel",
        ["adventurous", "free", "sunny"],
        (98.0, 120.0),
        false,
        [[0, 4, 1, 3], [0, 3, 5, 4], [5, 3, 0, 4], [0, 2, 3, 4]],
        [Guitar, Piano, Pad],
        [Strum, Broken, Offbeat],
        [Flute, Guitar, Marimba],
        [PickBass, SubBass],
        [Root, Synco],
        [Marimba, Guitar],
        [Folk, Pop, House],
        0.03,
        1.8,
        ["Window Over the Wing", "Coastline Postcard", "Night Bus South", "Passport Stamps", "Red Dirt Road", "Harbor Morning"]
    ),
    style!(
        "Emotional",
        ["sad", "tender", "reflective"],
        (60.0, 78.0),
        true,
        [[0, 5, 2, 6], [0, 3, 5, 4], [5, 2, 6, 0], [0, 4, 5, 3]],
        [Piano, Strings],
        [Broken, Hold],
        [Cello, Piano, Strings],
        [Cello, SubBass],
        [Long],
        [Piano],
        [Beat::None, Soft],
        0.0,
        3.6,
        ["The Empty Chair", "Before You Go", "Unsent", "Old Photographs", "Where We Left It", "Smaller Rooms"]
    ),
    style!(
        "Gaming",
        ["retro", "playful", "intense"],
        (126.0, 160.0),
        true,
        [[0, 5, 6, 4], [0, 3, 6, 2], [0, 6, 5, 4], [0, 2, 3, 4]],
        [Square, Super],
        [Offbeat, Stabs],
        [Square, Lead],
        [SynthBass, Square],
        [Octave, Pulse],
        [Square],
        [House, Rock, Break],
        0.0,
        0.7,
        ["Boss at the Gate", "Pixel Harvest", "Extra Life", "Save Point", "Dungeon Sprint", "Bonus Stage"]
    ),
    style!(
        "Relaxing",
        ["peaceful", "soothing", "gentle"],
        (60.0, 76.0),
        false,
        [[0, 3, 0, 3], [0, 2, 3, 4], [3, 0, 1, 4], [0, 5, 3, 0]],
        [Piano, Guitar, Glass],
        [Broken, Hold],
        [Flute, Piano, Glass],
        [SubBass],
        [Long, Bass::None],
        [Glass, Guitar],
        [Beat::None, Brushes],
        0.0,
        4.2,
        ["Warm Stones", "Lavender Field", "Tidepool", "Slow Breath", "Afternoon Hammock", "Candle Hour"]
    ),
    style!(
        "Inspirational",
        ["hopeful", "uplifting", "triumphant"],
        (84.0, 112.0),
        false,
        [[0, 4, 5, 3], [3, 4, 5, 0], [0, 2, 3, 4], [5, 3, 0, 4]],
        [Piano, Strings, Pad],
        [Quarters, Broken, Hold],
        [Strings, Bell, Piano],
        [SubBass, PickBass],
        [Root, Pulse],
        [Piano, Muted],
        [Pop, Epic, Soft],
        0.0,
        2.6,
        ["First Light Climb", "Begin Again", "Taller Than Yesterday", "Open Sky Promise", "Carry the Torch", "What We Build"]
    ),
];

pub struct Track {
    pub audio: Stereo,
    pub bpm: f32,
    pub key: String,
    pub instruments: Vec<String>,
}

struct Studio {
    cache: HashMap<(Inst, i32, i32, i32), Mono>,
    r: Rng,
    dry: Stereo,
    wet: Stereo,
    delay: Stereo,
    /// Everything that gives way to the kick
    music: Stereo,
    kicks: Vec<usize>,
}
#[derive(Clone, Copy)]
struct Slot {
    gain: f32,
    pan: f32,
    room: f32,
    echo: f32,
}
impl Studio {
    fn play(&mut self, i: Inst, midi: f32, at: f32, d: f32, v: f32, s: Slot) {
        let d = (d * 50.0).round().max(2.0) / 50.0;
        let vq = (v * 6.0).round().max(1.0);
        let key = (i, (midi * 10.0) as i32, (d * 50.0) as i32, vq as i32);
        if !self.cache.contains_key(&key) {
            let n = note(i, midi, d, vq / 6.0, &mut self.r);
            self.cache.insert(key, n);
        }
        let m = &self.cache[&key];
        let at = samples((at + self.r.range(0.0, 0.007)).max(0.0));
        let g = s.gain * (0.45 + 0.55 * v);
        add(&mut self.music, at, m, g, s.pan);
        if s.room > 0.0 {
            add(&mut self.wet, at, m, g * s.room, s.pan);
        }
        if s.echo > 0.0 {
            add(&mut self.delay, at, m, g * s.echo, s.pan);
        }
    }
    fn hit(&mut self, d: Drum, at: f32, v: f32) {
        let (g, pan, room) = match d {
            Drum::Kick => (0.95, 0.0, 0.0),
            Drum::Boom => (0.85, 0.0, 0.1),
            Drum::Snare => (0.62, 0.02, 0.14),
            Drum::Brush => (0.45, 0.1, 0.12),
            Drum::Clap => (0.6, -0.04, 0.2),
            Drum::Rim => (0.4, 0.2, 0.15),
            Drum::Hat => (0.24, 0.28, 0.0),
            Drum::Open => (0.2, 0.28, 0.05),
            Drum::Ride => (0.2, -0.35, 0.05),
            Drum::Crash => (0.24, -0.25, 0.25),
            Drum::Shaker => (0.3, -0.3, 0.05),
            Drum::Tom => (0.6, 0.25, 0.2),
            Drum::Taiko => (0.9, 0.0, 0.4),
            Drum::Tick => (0.3, 0.3, 0.3),
        };
        let m = drum(d, v * self.r.range(0.92, 1.0), &mut self.r);
        let i = samples((at + self.r.range(0.0, 0.004)).max(0.0));
        if matches!(d, Drum::Kick | Drum::Boom) {
            self.kicks.push(i);
        }
        add(&mut self.dry, i, &m, g, pan);
        if room > 0.0 {
            add(&mut self.wet, i, &m, g * room, pan);
        }
    }
}

#[derive(Clone, Copy)]
struct Note {
    /// Sixteenths from the start of the phrase
    at: usize,
    len: usize,
    /// Step above the root of the scale
    step: i32,
    v: f32,
}

/// Four bars: an idea, its answer, the idea again on the new chord, and an ending.
fn theme(chords: &[usize; 4], busy: f32, r: &mut Rng) -> Vec<Note> {
    const RHYTHMS: [&[usize]; 12] = [
        &[0, 4, 8, 12],
        &[0, 6, 8, 12],
        &[0, 3, 6, 8, 12],
        &[0, 8],
        &[0, 6, 12],
        &[0, 2, 4, 8, 10, 12],
        &[2, 4, 8, 14],
        &[0, 4, 6, 8, 12, 14],
        &[4, 6, 8, 12],
        &[0, 10, 12],
        &[0, 3, 6, 10, 12],
        &[0, 8, 11, 14],
    ];
    let choose = |r: &mut Rng| loop {
        let x = *r.pick(&RHYTHMS);
        let n = x.len() as f32;
        if (n - (2.0 + busy * 4.0)).abs() <= 1.6 {
            break x;
        }
    };
    let (a, b) = (choose(r), choose(r));
    let moves: Vec<i32> = (0..8).map(|_| *r.pick(&[-2, -1, -1, 1, 1, 2, 3, -3])).collect();
    let mut out = vec![];
    let mut at = 7 + r.below(4) as i32;
    for bar in 0..4 {
        let rh = if bar == 1 || bar == 3 { b } else { a };
        for (k, s) in rh.iter().enumerate() {
            let next = rh.get(k + 1).copied().unwrap_or(16);
            if bar == 3 && k + 1 == rh.len() {
                // Rests on the root or the third of the chord
                at = settle(at, chords[3] as i32, &[0, 2]);
                out.push(Note { at: bar * 16 + s, len: 16 - s, step: at, v: 0.8 });
                break;
            }
            at += moves[(k + bar % 2 * 3) % 8];
            at = at.clamp(4, 14);
            if s % 8 == 0 || r.chance(0.35) {
                at = settle(at, chords[bar] as i32, &[0, 2, 4]);
            }
            out.push(Note { at: bar * 16 + s, len: (next - s).min(8), step: at, v: if s % 8 == 0 { 0.85 } else { r.range(0.5, 0.75) } });
        }
    }
    out
}
fn settle(at: i32, root: i32, tones: &[i32]) -> i32 {
    (at - 3..=at + 3).filter(|s| tones.iter().any(|t| (s - root - t).rem_euclid(7) == 0)).min_by_key(|s| (s - at).abs()).unwrap_or(at)
}

pub fn compose(s: &Style, n: usize) -> Track {
    let seed = format!("bakuedit-music-1-{}-{n}", s.category);
    let mut r = Rng::new(&seed);
    let pick = |n: usize, k: usize, len: usize| (n * k + n / len.max(1)) % len.max(1);
    let bpm = (s.bpm.0 + (s.bpm.1 - s.bpm.0) * ((n as f32 * 0.37 + r.range(0.0, 0.2)) % 1.0)).round();
    let root = 45 + ((n * 5 + r.below(3)) % 12) as i32;
    let scale: [i32; 7] = if s.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
    let pitch = |step: i32| (root + 12 * step.div_euclid(7) + scale[step.rem_euclid(7) as usize]) as f32;
    // Each track of a style takes other instruments and patterns.
    let harmony = s.harmony[pick(n, 1, s.harmony.len())];
    let comp = s.comp[pick(n, 1, s.comp.len())];
    let lead = s.lead[pick(n + 1, 1, s.lead.len())];
    let bass = s.bass[pick(n, 1, s.bass.len())];
    let line = s.line[pick(n, 1, s.line.len())];
    let arp = s.arp[pick(n, 1, s.arp.len())];
    let beat = s.beat[pick(n, 1, s.beat.len())];
    let (ca, cb) = (s.chords[n % s.chords.len()], s.chords[(n + 1 + n / 4) % s.chords.len()]);
    let seventh = matches!(s.category, "Lo-fi" | "Ambient" | "Relaxing" | "Hip-hop") || r.chance(0.2);

    let sixteenth = 60.0 / bpm / 4.0;
    let bar = sixteenth * 16.0;
    // Between about 50 seconds and two and a half minutes
    let blocks: &[(char, usize)] = match n % 6 {
        0 => &[('i', 4), ('a', 8), ('b', 8), ('c', 4), ('b', 8), ('o', 4)],
        1 => &[('i', 4), ('a', 8), ('b', 8), ('a', 8), ('c', 4), ('b', 8), ('b', 4), ('o', 4)],
        2 => &[('a', 4), ('b', 8), ('c', 4), ('b', 8), ('o', 4)],
        3 => &[('i', 4), ('a', 4), ('b', 8), ('a', 4), ('b', 8), ('o', 4)],
        4 => &[('i', 8), ('a', 8), ('b', 8), ('c', 8), ('b', 8), ('o', 4)],
        _ => &[('i', 4), ('b', 8), ('a', 8), ('b', 8), ('o', 4)],
    };
    let busy = ((s.bpm.0 + s.bpm.1) / 2.0 - 60.0) / 80.0;
    let (ta, tb) = (theme(&ca, busy.clamp(0.1, 0.9), &mut r), theme(&cb, (busy + 0.2).clamp(0.2, 1.0), &mut r));
    let total: usize = blocks.iter().map(|b| b.1).sum();
    let length = samples(bar * total as f32 + s.room + 1.0);
    let blank = || vec![[0.0f32; 2]; length];
    let mut st = Studio {
        cache: HashMap::new(),
        r: Rng::new(&(seed + "-play")),
        dry: blank(),
        wet: blank(),
        delay: blank(),
        music: blank(),
        kicks: vec![],
    };
    let mut used = vec![];
    let mut at_bar = 0;
    for (bi, (kind, bars)) in blocks.iter().enumerate() {
        let (chords, th) = if *kind == 'b' { (&cb, &tb) } else { (&ca, &ta) };
        let loud = match kind {
            'i' | 'o' => 0.6,
            'a' => 0.8,
            'c' => 0.65,
            _ => 1.0,
        };
        for b in 0..*bars {
            let t0 = (at_bar + b) as f32 * bar;
            let last = *kind == 'o' && b + 1 == *bars;
            let deg = if last { 0 } else { chords[b % 4] as i32 };
            let time = |x: f32| t0 + (x + if (x as usize) % 2 == 1 { s.swing * 2.0 } else { 0.0 }) * sixteenth;
            // Chord tones, kept in one range so that the voices move little
            let mut tones: Vec<f32> = [0, 2, 4, 6][..if seventh { 4 } else { 3 }]
                .iter()
                .map(|k| {
                    let mut p = pitch(deg + k);
                    while p > 67.0 {
                        p -= 12.0;
                    }
                    while p < 52.0 {
                        p += 12.0;
                    }
                    p
                })
                .collect();
            tones.sort_by(f32::total_cmp);
            let slot = Slot { gain: 0.2 * loud, pan: 0.0, room: 0.35, echo: 0.0 };
            used.push(harmony);
            if last {
                for (k, p) in tones.iter().enumerate() {
                    st.play(harmony, *p, t0, bar * 0.9, 0.6, Slot { pan: k as f32 * 0.2 - 0.2, ..slot });
                }
            } else if harmony == Power {
                let p = tones.iter().copied().fold(99.0, f32::min).min(pitch(deg)) - if pitch(deg) > 52.0 { 12.0 } else { 0.0 };
                let steps: &[(f32, f32)] = match comp {
                    Chug => &[(0.0, 1.6), (2.0, 1.2), (4.0, 1.2), (6.0, 1.6), (8.0, 1.2), (10.0, 1.6), (12.0, 1.2), (14.0, 1.6)],
                    Hold => &[(0.0, 15.0)],
                    _ => &[(0.0, 3.6), (4.0, 1.6), (6.0, 3.6), (10.0, 2.0), (12.0, 3.6)],
                };
                for (x, d) in steps {
                    let v = if *x % 8.0 == 0.0 { 0.9 } else { 0.65 };
                    st.play(Power, p, time(*x), d * sixteenth, v, Slot { gain: 0.3 * loud, pan: -0.55, room: 0.1, ..slot });
                    st.play(Power, p + 0.06, time(*x) + 0.011, d * sixteenth, v, Slot { gain: 0.3 * loud, pan: 0.55, room: 0.1, ..slot });
                }
            } else {
                let chord = |st: &mut Studio, x: f32, d: f32, v: f32, strum: f32| {
                    for (k, p) in tones.iter().enumerate() {
                        st.play(
                            harmony,
                            *p,
                            time(x) + k as f32 * strum,
                            d * sixteenth,
                            v,
                            Slot { pan: (k as f32 / (tones.len() - 1) as f32 - 0.5) * 0.7, ..slot },
                        );
                    }
                };
                match comp {
                    Hold => chord(&mut st, 0.0, 15.8, 0.6, 0.0),
                    Quarters => (0..4).for_each(|k| chord(&mut st, k as f32 * 4.0, 3.6, if k % 2 == 0 { 0.7 } else { 0.5 }, 0.0)),
                    Offbeat => (0..4).for_each(|k| chord(&mut st, k as f32 * 4.0 + 2.0, 1.7, 0.7, 0.0)),
                    Stabs => [(0.0, 2.5), (3.0, 2.0), (6.0, 1.5), (10.0, 2.5), (12.0, 1.5)]
                        .iter()
                        .for_each(|(x, d)| chord(&mut st, *x, *d, 0.75, 0.0)),
                    Strum => [(0.0, 4.0, 0.8), (4.0, 2.0, 0.55), (6.0, 4.0, 0.7), (10.0, 2.0, 0.5), (12.0, 2.0, 0.65), (14.0, 2.0, 0.5)]
                        .iter()
                        .for_each(|(x, d, v)| chord(&mut st, *x, *d, *v, 0.012)),
                    Chug => (0..8).for_each(|k| chord(&mut st, k as f32 * 2.0, 1.4, if k % 4 == 0 { 0.85 } else { 0.5 }, 0.0)),
                    Broken => {
                        let up: Vec<f32> = tones.iter().copied().chain([tones[0] + 12.0]).collect();
                        let order = [0, 2, 1, up.len() - 1, 2, 1, up.len() - 1, 2];
                        for (k, o) in order.iter().enumerate() {
                            st.play(
                                harmony,
                                up[*o % up.len()],
                                time(k as f32 * 2.0),
                                5.0 * sixteenth,
                                if k % 4 == 0 { 0.75 } else { 0.5 },
                                Slot { pan: *o as f32 * 0.15 - 0.2, gain: slot.gain * 1.25, ..slot },
                            );
                        }
                    }
                }
            }
            // A second layer under the main part
            if *kind == 'b' && !last && !matches!(harmony, Pad | Strings | Choir | Glass) {
                let under = if s.minor { Strings } else { Pad };
                used.push(under);
                for (k, p) in tones.iter().enumerate() {
                    st.play(under, *p, t0, bar * 0.97, 0.45, Slot { gain: 0.085, pan: k as f32 * 0.5 - 0.5, room: 0.5, echo: 0.0 });
                }
            }
            // Bass
            if line != Bass::None && *kind != 'i' && !(*kind == 'c' && b < 2) {
                used.push(bass);
                let mut p = pitch(deg);
                let floor = if bass == Cello { 36.0 } else { 28.0 };
                while p >= floor + 12.0 {
                    p -= 12.0;
                }
                let fifth = pitch(deg + 4) - pitch(deg);
                let hits: Vec<(f32, f32, f32)> = if last {
                    vec![(0.0, 14.0, 0.0)]
                } else {
                    match line {
                        Long | Bass::None => vec![(0.0, 15.5, 0.0)],
                        Root => vec![(0.0, 7.0, 0.0), (8.0, 5.0, 0.0), (14.0, 2.0, fifth)],
                        Pulse => (0..8).map(|k| (k as f32 * 2.0, 1.7, 0.0)).collect(),
                        Walk => vec![
                            (0.0, 3.6, 0.0),
                            (4.0, 3.6, pitch(deg + 2) - pitch(deg)),
                            (8.0, 3.6, fifth),
                            (12.0, 3.6, pitch(deg + 2) - pitch(deg)),
                        ],
                        Octave => (0..8).map(|k| (k as f32 * 2.0, 1.6, if k % 2 == 1 { 12.0 } else { 0.0 })).collect(),
                        Synco => vec![(0.0, 2.8, 0.0), (3.0, 2.6, 0.0), (6.0, 3.6, 0.0), (10.0, 1.7, fifth), (12.0, 3.0, 0.0)],
                    }
                };
                for (x, d, up) in hits {
                    st.play(bass, p + up, time(x), d * sixteenth, 0.8, Slot { gain: 0.42 * loud, pan: 0.0, room: 0.0, echo: 0.0 });
                }
            }
            // Arpeggio
            if matches!(kind, 'b' | 'c') && !last || (*kind == 'i' && s.beat[0] == Beat::None) {
                used.push(arp);
                let every = if busy > 0.55 { 1 } else { 2 };
                let up: Vec<f32> = tones.iter().map(|p| p + 12.0).chain([tones[0] + 24.0]).collect();
                for k in (0..16).step_by(every) {
                    let i = (k / every) * if n % 2 == 0 { 1 } else { 3 } % up.len();
                    st.play(
                        arp,
                        up[i % up.len()],
                        time(k as f32),
                        sixteenth * every as f32 * 1.2,
                        if k % 4 == 0 { 0.6 } else { 0.4 },
                        Slot { gain: 0.1, pan: if k % 2 == 0 { -0.45 } else { 0.45 }, room: 0.4, echo: 0.35 },
                    );
                }
            }
            // Drums
            if beat != Beat::None && !last {
                let level = match kind {
                    'i' => 0.0,
                    'o' => 0.6,
                    'c' => 0.5,
                    _ => 1.0,
                };
                let fill = b + 1 == *bars && *kind != 'o' && bi + 1 < blocks.len();
                groove(&mut st, beat, level, fill, b, &time);
                if b == 0 && *kind == 'b' {
                    st.hit(Drum::Crash, t0, 0.8);
                }
            }
        }
        // The theme
        if matches!(kind, 'a' | 'b') || *kind == 'c' && n % 2 == 1 {
            used.push(lead);
            let octave = match lead {
                Bell | Glass => 12.0,
                Cello => -12.0,
                Power => -12.0,
                _ => 0.0,
            };
            for p in 0..bars / 4 {
                for x in th {
                    // The second time around, some notes jump up.
                    let lift = if p % 2 == 1 && x.at % 16 == 8 && *kind == 'b' { 2 } else { 0 };
                    let t = (at_bar + p * 4) as f32 * bar + (x.at as f32 + if x.at % 2 == 1 { s.swing * 2.0 } else { 0.0 }) * sixteenth;
                    st.play(
                        lead,
                        pitch(x.step + 7 + lift) + octave,
                        t,
                        x.len as f32 * sixteenth * 0.95,
                        x.v,
                        Slot { gain: 0.27 * loud, pan: 0.06, room: 0.4, echo: 0.22 },
                    );
                }
            }
        }
        at_bar += bars;
    }

    // Mix: the music makes room for the kick, then room and echo are added.
    let mut duck = vec![1f32; st.music.len()];
    let depth = match beat {
        House => 0.55,
        Trap | Break | Rock | Pop => 0.25,
        _ => 0.12,
    };
    for k in &st.kicks {
        for i in 0..samples(0.24) {
            if let Some(d) = duck.get_mut(k + i) {
                let x = i as f32 / samples(0.24) as f32;
                *d = d.min(1.0 - depth * (1.0 - x).powi(2) * (i as f32 / 200.0).min(1.0));
            }
        }
    }
    st.music.iter_mut().zip(&duck).for_each(|(x, d)| *x = [x[0] * d, x[1] * d]);
    let e = echo(&st.delay, sixteenth * 3.0, 0.42, 5);
    let mut out = st.music;
    mix(&mut out, 0, &e, 0.7);
    mix(&mut st.wet, 0, &e, 0.25);
    let w = reverb(&st.wet, s.room, 0.35, 0.02);
    mix(&mut out, 0, &w, 0.8);
    mix(&mut out, 0, &st.dry, 1.0);
    if s.category == "Lo-fi" {
        lofi(&mut out, &mut r);
    }
    each(&mut out, |m| highpass(m, 28.0, 0.7));
    drive(&mut out, 0.6);
    let end = samples(bar * total as f32 + 0.5);
    out.truncate(end.max(samples(20.0)));
    fades(&mut out, 0.005, bar.min(2.5));
    master(&mut out, -17.0);
    let mut instruments: Vec<String> = used.iter().map(|i| i.name().to_string()).collect();
    if beat != Beat::None {
        instruments.push(if beat == Epic { "cinematic drums" } else { "drums" }.into());
    }
    instruments.sort();
    instruments.dedup();
    const KEYS: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    Track { audio: out, bpm, key: format!("{} {}", KEYS[(root % 12) as usize], if s.minor { "minor" } else { "major" }), instruments }
}

fn groove(st: &mut Studio, beat: Beat, level: f32, fill: bool, bar: usize, time: &dyn Fn(f32) -> f32) {
    use Drum::*;
    let mut play = |d: Drum, l: &[(f32, f32)]| {
        for (x, v) in l {
            if !(fill && *x >= 12.0 && matches!(d, Snare | Clap | Kick)) {
                st.hit(d, time(*x), v * level.max(0.35));
            }
        }
    };
    if level == 0.0 {
        // The introduction only hints at the beat.
        match beat {
            Epic => play(Taiko, &[(0.0, 0.5)]),
            Clock => play(Tick, &[(0.0, 0.7), (4.0, 0.5), (8.0, 0.7), (12.0, 0.5)]),
            _ => play(Hat, &[(0.0, 0.7), (4.0, 0.5), (8.0, 0.7), (12.0, 0.5)]),
        }
        return;
    }
    let full = level > 0.55;
    let eighths: Vec<(f32, f32)> = (0..8).map(|k| (k as f32 * 2.0, if k % 2 == 0 { 0.9 } else { 0.55 })).collect();
    let sixteenths: Vec<(f32, f32)> = (0..16).map(|k| (k as f32, [0.9, 0.35, 0.6, 0.4][k % 4])).collect();
    match beat {
        BoomBap => {
            play(Kick, if bar % 2 == 0 { &[(0.0, 1.0), (7.0, 0.6), (10.0, 0.9)] } else { &[(0.0, 1.0), (3.0, 0.5), (10.0, 0.9)] });
            play(Snare, &[(4.0, 0.9), (12.0, 0.95)]);
            play(Hat, &eighths);
        }
        Trap => {
            play(Boom, if bar % 2 == 0 { &[(0.0, 1.0), (6.0, 0.7)] } else { &[(0.0, 1.0), (10.0, 0.8)] });
            play(Clap, &[(8.0, 1.0)]);
            play(Hat, &sixteenths);
            if bar % 4 == 3 {
                play(Hat, &[(14.33, 0.6), (14.67, 0.7), (15.33, 0.7), (15.67, 0.8)]);
            }
        }
        House => {
            play(Kick, &[(0.0, 1.0), (4.0, 0.95), (8.0, 1.0), (12.0, 0.95)]);
            if full {
                play(Clap, &[(4.0, 0.8), (12.0, 0.85)]);
                play(Open, &[(2.0, 0.8), (6.0, 0.8), (10.0, 0.8), (14.0, 0.8)]);
                play(Shaker, &sixteenths);
            }
        }
        Break => {
            play(Kick, if bar % 2 == 0 { &[(0.0, 1.0), (10.0, 0.9)] } else { &[(0.0, 1.0), (2.0, 0.7), (10.0, 0.9)] });
            play(Snare, &[(4.0, 0.95), (7.0, 0.3), (9.0, 0.3), (12.0, 0.95)]);
            play(Hat, &eighths);
            play(Shaker, &sixteenths);
        }
        Rock => {
            play(Kick, if bar % 2 == 0 { &[(0.0, 1.0), (8.0, 0.95), (10.0, 0.8)] } else { &[(0.0, 1.0), (6.0, 0.7), (8.0, 0.95)] });
            play(Snare, &[(4.0, 1.0), (12.0, 1.0)]);
            play(if full { Ride } else { Hat }, &eighths);
        }
        Pop => {
            play(Kick, &[(0.0, 1.0), (6.0, 0.6), (8.0, 0.95)]);
            play(Clap, &[(4.0, 0.8), (12.0, 0.8)]);
            play(Hat, &eighths);
            play(Shaker, &sixteenths);
        }
        Soft => {
            play(Kick, &[(0.0, 0.75), (8.0, 0.65)]);
            play(Rim, &[(4.0, 0.7), (12.0, 0.7)]);
            play(Shaker, &eighths);
        }
        Epic => {
            play(
                Taiko,
                if bar % 2 == 0 {
                    &[(0.0, 1.0), (6.0, 0.6), (8.0, 0.8), (12.0, 0.7)]
                } else {
                    &[(0.0, 1.0), (3.0, 0.5), (6.0, 0.6), (10.0, 0.7), (12.0, 0.8), (14.0, 0.8)]
                },
            );
            if full {
                play(Tom, &[(2.0, 0.4), (4.0, 0.55), (10.0, 0.45)]);
            }
        }
        Clock => {
            play(Tick, &[(0.0, 0.9), (4.0, 0.6), (8.0, 0.9), (12.0, 0.6)]);
            play(Boom, &[(0.0, 0.8)]);
            if full {
                play(Tom, &[(12.0, 0.4), (14.0, 0.5)]);
            }
        }
        Folk => {
            play(Kick, &[(0.0, 0.8), (8.0, 0.75)]);
            play(Clap, &[(4.0, 0.5), (12.0, 0.55)]);
            play(Shaker, &eighths);
        }
        Brushes => {
            play(Kick, &[(0.0, 0.6), (10.0, 0.45)]);
            play(Brush, &[(4.0, 0.8), (7.0, 0.3), (12.0, 0.85), (15.0, 0.3)]);
            play(Ride, &[(0.0, 0.5), (4.0, 0.6), (7.0, 0.35), (8.0, 0.5), (12.0, 0.6), (15.0, 0.35)]);
        }
        Beat::None => {}
    }
    if fill {
        let d = if beat == Epic {
            Taiko
        } else if matches!(beat, Rock | Break) {
            Tom
        } else {
            Snare
        };
        for k in 0..4 {
            st.hit(d, time(12.0 + k as f32), (0.5 + k as f32 * 0.14) * level);
        }
    }
}

/// Tape movement, a worn top end and a little crackle
fn lofi(s: &mut Stereo, r: &mut Rng) {
    let n = s.len();
    let sec = n as f32 / SR;
    let wow = drift(sec, 0.8, r);
    let src = s.clone();
    for i in 0..n {
        let x = i as f32 - (wow[i.min(wow.len() - 1)] * 90.0);
        let (k, f) = (x.max(0.0) as usize, x.max(0.0).fract());
        for c in 0..2 {
            let (a, b) = (src[k.min(n - 1)][c], src[(k + 1).min(n - 1)][c]);
            s[i][c] = a + (b - a) * f;
        }
    }
    each(s, |m| lowpass(m, 5200.0, 0.7));
    let mut crackle: Mono = (0..n).map(|_| if r.chance(0.00012) { r.noise() * 0.5 } else { r.noise() * 0.0035 }).collect();
    bandpass(&mut crackle, 2800.0, 0.6);
    add(s, 0, &crackle, 0.6, 0.0);
}
