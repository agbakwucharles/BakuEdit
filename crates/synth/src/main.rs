//! Builds the audio library: cargo run --release -p bakuedit-synth -- <folder> [part of a name]
//!
//! With a part of a name it only writes the matching sounds, to listen to them. Without one it also writes the packs,
//! the catalog, the license records and docs/AUDIO_LICENSES.md, after checking every file.

mod dsp;
mod inst;
mod music;
mod sfx;

use bakuedit_engine::{
    api::coarse,
    audio::{analyze, store::Store},
    ffmpeg,
    jobs::Cancel,
    library::{Asset, Catalog, License, Pack, build_pack, sha256_file},
    media::probe,
    time::seconds,
};
use dsp::*;
use std::{
    collections::{BTreeMap, HashSet},
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

const VERSION: &str = "1.0.0";
const AUTHOR: &str = "BakuEdit";

type Job = Box<dyn Fn() -> (Asset, Stereo) + Send + Sync>;

fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            o.push(c)
        } else if !o.ends_with('-') {
            o.push('-')
        }
    }
    o.trim_matches('-').into()
}

fn base(id: String, name: &str, kind: &str, category: &str) -> Asset {
    Asset {
        file: format!("{id}.ogg"),
        source: format!(
            "Composed and synthesized for BakuEdit by the program in crates/synth, version {VERSION}, seed “{id}”. No recordings or samples were used."
        ),
        id,
        name: name.into(),
        kind: kind.into(),
        category: category.into(),
        format: "ogg".into(),
        author: AUTHOR.into(),
        license: License {
            id: "CC0-1.0".into(),
            url: "https://creativecommons.org/publicdomain/zero/1.0/".into(),
            commercial: true,
            redistribution: true,
            attribution: String::new(),
        },
        ..Default::default()
    }
}

fn jobs() -> Vec<Job> {
    let mut l: Vec<Job> = vec![];
    for s in &music::STYLES {
        for (n, name) in s.names.iter().enumerate() {
            l.push(Box::new(move || {
                let t = music::compose(s, n);
                let mut a = base(format!("music-{}", slug(name)), name, "music", s.category);
                // The first mood fits the whole style, the others alternate.
                a.moods = vec![s.moods[0].into(), s.moods[1 + n % (s.moods.len() - 1)].into()];
                a.bpm = Some(t.bpm as f64);
                a.key = Some(t.key);
                a.instruments = t.instruments;
                a.tags = vec![slug(s.category), if s.minor { "minor" } else { "major" }.into(), "instrumental".into()];
                (a, t.audio)
            }));
        }
    }
    for f in sfx::all() {
        l.push(Box::new(move || {
            let mut a = base(format!("{}-{}", f.kind, slug(&f.name)), &f.name, f.kind, f.category);
            let mut s = (f.audio)(&mut Rng::new(&format!("bakuedit-1-{}", a.id)));
            trim(&mut s, f.kind == "ambience");
            master(&mut s, f.level);
            a.tags = f.tags.iter().map(|t| t.to_string()).collect();
            (a, s)
        }));
    }
    l
}

/// Cuts silence at the end, and at the beginning of effects.
fn trim(s: &mut Stereo, keep: bool) {
    if keep {
        return;
    }
    let top = s.iter().map(|x| x[0].abs().max(x[1].abs())).fold(0.0, f32::max);
    let on = |x: &[f32; 2]| x[0].abs().max(x[1].abs()) > top * 0.0015;
    let end = s.iter().rposition(on).unwrap_or(0) + samples(0.03);
    s.truncate(end.min(s.len()).max(samples(0.12)));
    let start = s.iter().position(on).unwrap_or(0);
    s.drain(..start.saturating_sub(24));
    let n = s.len();
    let k = samples(0.012).min(n);
    for i in 0..k {
        let g = i as f32 / k as f32;
        let x = &mut s[n - 1 - i];
        *x = [x[0] * g, x[1] * g];
    }
}

fn encode(s: &Stereo, to: &Path, rate: &str) {
    let mut c = ffmpeg::command(&ffmpeg::ffmpeg().expect("FFmpeg"));
    // Without a random serial number, the same sound always gives the same file.
    c.args([
        "-y",
        "-v",
        "error",
        "-f",
        "f32le",
        "-ar",
        "48000",
        "-ac",
        "2",
        "-i",
        "-",
        "-map_metadata",
        "-1",
        "-c:a",
        "libopus",
        "-b:a",
        rate,
        "-application",
        "audio",
        "-fflags",
        "+bitexact",
        "-flags:a",
        "+bitexact",
        "-serial_offset",
        "1",
    ])
    .arg(to)
    .stdin(Stdio::piped());
    let mut child = c.spawn().expect("start FFmpeg");
    let b: Vec<u8> = s.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    child.stdin.take().expect("piped").write_all(&b).expect("write");
    assert!(child.wait().expect("FFmpeg").success(), "{}", to.display());
}

fn pack_of(a: &Asset, first: bool) -> &'static str {
    match (a.kind.as_str(), a.category.as_str()) {
        ("music", "Upbeat" | "Lo-fi" | "Corporate" | "Cinematic" | "Acoustic" | "Fitness and motivation") if first => "essentials",
        ("sfx", "Interface") => "essentials",
        ("transition", _) if first => "essentials",
        ("music", "Cinematic" | "Suspense" | "Documentary" | "Emotional" | "Ambient") => "cinematic-music",
        ("music", "Lo-fi" | "Upbeat" | "Travel" | "Acoustic" | "Relaxing" | "Hip-hop") => "creator-music",
        ("music", "Fitness and motivation" | "Rock" | "Electronic") | ("sfx", "Sports and fitness") => "fitness-music",
        ("music", "Corporate" | "Technology" | "Inspirational") => "business-music",
        ("music", _) => "retro-audio",
        ("sfx", "Technology") if a.tags.iter().any(|t| t == "glitch" || t == "data") => "retro-audio",
        ("sfx", "Content creation" | "Everyday") => "podcast-effects",
        ("sfx", "Nature") | ("ambience", _) => "nature-ambience",
        ("sfx", "Technology") => "technology-effects",
        _ => "cinematic-transitions",
    }
}
const PACKS: [(&str, &str, &str); 10] = [
    (
        "essentials",
        "BakuEdit Essentials",
        "A small start: music for common videos, interface sounds and transitions. It comes with the app.",
    ),
    ("cinematic-music", "Cinematic Music Pack", "Cinematic, suspense, documentary, emotional and ambient music"),
    ("creator-music", "Creator Music Pack", "Lo-fi, upbeat, travel, acoustic, hip-hop and relaxing music"),
    ("fitness-music", "Fitness Music Pack", "Fitness, rock and electronic music with gym and sports effects"),
    ("business-music", "Business Music Pack", "Corporate, technology and inspirational music"),
    ("podcast-effects", "Podcast Sound Effects Pack", "Everyday sounds, applause, countdowns, comedy and reveals"),
    ("nature-ambience", "Nature Ambience Pack", "Nature sounds and seamless background loops of places"),
    ("technology-effects", "Technology Sound Effects Pack", "Machines, pulses and science fiction"),
    ("cinematic-transitions", "Cinematic Transitions Pack", "Impacts, risers, booms, tension and audio transitions"),
    ("retro-audio", "Retro Audio Pack", "Game music with glitches and computer sounds"),
];

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().expect("the folder to write to"));
    let only = args.next();
    std::fs::create_dir_all(&out).expect("create the folder");
    let all = jobs();
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, Asset, Vec<f32>)>> = Mutex::default();
    let store = Store::new(out.join(".sound"));
    let started = std::time::Instant::now();
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..cores.saturating_sub(2).clamp(1, 12) {
            s.spawn(|| {
                while let Some((i, f)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| all.get(i).map(|f| (i, f))) {
                    if let Some(o) = &only {
                        // Names are only known after composing, so skip by a dry look at the list.
                        if !names()[i].contains(o.as_str()) {
                            continue;
                        }
                    }
                    let (mut a, audio) = f();
                    let p = out.join(&a.file);
                    encode(&audio, &p, if a.kind == "music" { "112k" } else { "96k" });
                    let m = probe::probe(&p).expect("read the file back");
                    a.duration = (seconds(m.duration) * 100.0).round() / 100.0;
                    a.size = m.size;
                    a.sha256 = sha256_file(&p, &Cancel::default()).expect("hash");
                    let pcm = store.base(&m, &Cancel::default(), &mut |_| {}).expect("decode");
                    a.preview = coarse(&pcm, &Cancel::default()).expect("waveform");
                    let l = analyze::loudness(&p, 0.0, seconds(m.duration), &Cancel::default()).expect("measure");
                    a.loudness = Some(l.integrated).filter(|v| v.is_finite() && *v > -69.0);
                    check(&a, &audio, l.peak);
                    done.lock().expect("no panic").push((i, a, bands(&audio)));
                }
            });
        }
    });
    drop(std::fs::remove_dir_all(out.join(".sound")));
    let mut done = done.into_inner().expect("no panic");
    done.sort_by_key(|d| d.0);
    println!("{} sounds in {:.0} s", done.len(), started.elapsed().as_secs_f64());
    // Two sounds with nearly the same spectrum and length would be padding, not variety.
    for (i, a) in done.iter().enumerate() {
        for b in &done[..i] {
            let d = a.2.iter().zip(&b.2).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.2.len() as f32;
            if d < 0.6 && (a.1.duration - b.1.duration).abs() < 0.05 * a.1.duration {
                println!("similar: {} and {} ({d:.2} dB)", a.1.id, b.1.id);
            }
        }
    }
    if only.is_some() {
        return;
    }
    let mut firsts = HashSet::new();
    let mut assets: Vec<Asset> = done.into_iter().map(|d| d.1).collect();
    for a in &mut assets {
        // Of transitions, the first of each family is essential.
        let family =
            if a.kind == "transition" { a.name.split([',', ' ']).take(2).collect::<Vec<_>>().join(" ") } else { a.category.clone() };
        let first = firsts.insert((a.kind.clone(), family));
        a.pack = pack_of(a, first).into();
        a.check().expect("complete entry");
    }
    let mut packs = vec![];
    for (id, name, text) in PACKS {
        let own: Vec<Asset> = assets.iter().filter(|a| a.pack == id).cloned().collect();
        let files: Vec<PathBuf> = own.iter().map(|a| out.join(&a.file)).collect();
        let mut p = Pack {
            id: id.into(),
            name: name.into(),
            version: VERSION.into(),
            description: text.into(),
            author: AUTHOR.into(),
            assets: own,
            ..Default::default()
        };
        let file = format!("{id}-{VERSION}.bakupack");
        build_pack(p.clone(), &files, &out.join(&file), &Cancel::default()).expect("build the pack");
        p.size = out.join(&file).metadata().expect("written").len();
        p.sha256 = sha256_file(&out.join(&file), &Cancel::default()).expect("hash");
        p.file = file;
        p.asset_ids = p.assets.iter().map(|a| a.id.clone()).collect();
        println!("{name}: {} assets, {:.1} MB", p.assets.len(), p.size as f64 / 1e6);
        p.assets = vec![];
        packs.push(p);
    }
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    assets.iter().for_each(|a| *count.entry(&a.kind).or_default() += 1);
    println!("{count:?}");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let c = Catalog {
        format: "bakuedit-catalog".into(),
        format_version: 1,
        name: "BakuEdit audio library".into(),
        updated: std::env::var("BAKUEDIT_CATALOG_DATE").unwrap_or_default(),
        packs: packs.clone(),
        assets: assets.clone(),
    };
    let text = serde_json::to_string(&c).expect("catalog");
    Catalog::parse(&text).expect("valid catalog");
    std::fs::write(out.join("catalog.json"), &text).expect("write");
    std::fs::write(root.join("catalogs/audio.json"), text + "\n").expect("write");
    records(&root, &packs, &assets);
    std::fs::create_dir_all(root.join("assets/audio")).expect("create");
    std::fs::copy(out.join(&packs[0].file), root.join("assets/audio/essentials.bakupack")).expect("copy");
}

fn names() -> &'static Vec<String> {
    static N: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        music::STYLES
            .iter()
            .flat_map(|s| s.names.iter().map(|n| format!("music-{}", slug(n))))
            .chain(sfx::all().iter().map(|f| format!("{}-{}", f.kind, slug(&f.name))))
            .collect()
    });
    &N
}

fn check(a: &Asset, s: &Stereo, peak: f64) {
    let top = s.iter().map(|x| x[0].abs().max(x[1].abs())).fold(0.0, f32::max);
    let bad = s.iter().any(|x| !x[0].is_finite() || !x[1].is_finite());
    assert!(!bad && top > 0.05 && top <= 1.0, "{} is broken: peak {top}", a.id);
    if peak > 0.3 {
        println!("{}: the encoded file peaks at {peak:.1} dB", a.id);
    }
    if a.kind != "ambience" {
        return;
    }
    // A loop must not click where it starts again.
    let (n, step) = (s.len(), s.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max));
    assert!((s[0][0] - s[n - 1][0]).abs() <= step * 1.2, "{} does not repeat cleanly", a.id);
}

/// Energy in 16 bands and 8 parts of the time, in dB
fn bands(s: &Stereo) -> Vec<f32> {
    let part = (s.len() / 8).max(1);
    let mut out = vec![];
    for b in 0..16 {
        let f = 50.0 * 2f32.powf(b as f32 * 0.55);
        let mut m: Mono = s.iter().map(|x| x[0] + x[1]).collect();
        bandpass(&mut m, f, 2.0);
        out.extend(
            m.chunks(part).take(8).map(|c| (10.0 * (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32 + 1e-9).log10()).max(-70.0)),
        );
    }
    out
}

fn records(root: &Path, packs: &[Pack], assets: &[Asset]) {
    let dir = root.join("licenses/audio");
    std::fs::create_dir_all(&dir).expect("create");
    let mut md = String::from(
        "# Audio licenses\n\n<!-- Written by crates/synth. Do not edit by hand. -->\n\n\
This file lists the rights of every sound in the BakuEdit audio library. The same facts are machine-readable in `licenses/audio/`, one file per pack and one record per sound, and inside each pack.\n\n\
## Where the sounds come from\n\n\
All of them were made for this project by the program in `crates/synth`. It composes music from chord sequences, rhythms and themes that a random generator picks, and builds every tone and noise with oscillators, filters and models of strings and percussion. It uses no recordings, samples, or existing songs, and no sounds from other editors. Anyone can run the program and get the same sounds again.\n\n\
Names such as “Coffee Shop” or “Applause” describe what a sound is meant to resemble. They are synthesized, not recorded there.\n\n\
## License\n\n\
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/): use in commercial videos is permitted, passing the files on is permitted, and naming an author is not required. This covers the composition and the recording.\n\n\
CC0 is a statement about these files. It is not a promise about other people's systems: an automatic copyright detection service can still raise a claim, for example when someone else registers music that contains the same sounds. The records here can help to answer such a claim.\n\n\
## Quality\n\n\
Every file is checked by the program: it can be decoded, is not silent, does not clip, and has a measured loudness. Loops are checked for a clean restart. A machine made these checks. They do not say whether a track is good music.\n",
    );
    for p in packs {
        let own: Vec<&Asset> = assets.iter().filter(|a| a.pack == p.id).collect();
        let list: Vec<_> = own.iter().map(|a| serde_json::json!({ "id": a.id, "name": a.name, "file": a.file, "sha256": a.sha256, "author": a.author, "source": a.source, "license": a.license })).collect();
        std::fs::write(
            dir.join(format!("{}.json", p.id)),
            serde_json::to_string_pretty(&serde_json::json!({ "pack": p.id, "version": p.version, "records": list })).expect("json") + "\n",
        )
        .expect("write");
        md += &format!(
            "\n## {}\n\n{}\n\nLicense of all {} sounds: CC0-1.0. Author: {AUTHOR}. Commercial use: yes. Redistribution: yes. Attribution: not required.\n\n| Sound | Category | Length | SHA-256 |\n| --- | --- | --- | --- |\n",
            p.name,
            p.description,
            own.len()
        );
        for a in own {
            md += &format!("| {} | {} | {:.1} s | `{}…` |\n", a.name, a.category, a.duration, &a.sha256[..12]);
        }
    }
    std::fs::write(root.join("docs/AUDIO_LICENSES.md"), md).expect("write");
}
