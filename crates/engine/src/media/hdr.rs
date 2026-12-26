//! HDR recordings (HLG and PQ) in a standard picture.
//!
//! FFmpeg's own tone mapping needs a library that many builds lack. Its color tables are always there, so the
//! conversion is computed once and written as such a table. Everything that decodes a picture uses the same one.
use crate::{error::Result, model::Media};
use std::{path::PathBuf, process::Command, sync::OnceLock};

/// Brightness of white paper in HDR recordings, by ITU-R BT.2408, and the brightest highlight that stays visible
const WHITE: f64 = 203.0;
const PEAK: f64 = 1000.0 / WHITE;
const SIZE: usize = 49;

static DIR: OnceLock<PathBuf> = OnceLock::new();
/// Where the tables are kept. Only the first call counts.
pub fn keep_in(cache: &std::path::Path) {
    DIR.get_or_init(|| cache.join("hdr"));
}

/// `hlg` or `pq`, from the transfer function that the file states
fn kind(m: &Media) -> Option<&'static str> {
    match m.color.rsplit('/').next() {
        Some("arib-std-b67") => Some("hlg"),
        Some("smpte2084") => Some("pq"),
        _ => None,
    }
}
pub fn is(m: &Media) -> bool {
    kind(m).is_some()
}

/// The filters after scaling: nothing for a standard picture. The command gets the folder of the table as its
/// working folder, because a path inside of a filter would need escaping. So its files must have complete paths.
pub fn filter(m: &Media, c: &mut Command) -> Result<String> {
    let Some(k) = kind(m) else { return Ok(String::new()) };
    let dir =
        DIR.get_or_init(|| tempfile::Builder::new().prefix("bakuedit-hdr-").tempdir().map_or_else(|_| std::env::temp_dir(), |d| d.keep()));
    let (name, to) = (format!("{k}.cube"), dir.join(format!("{k}.cube")));
    if !to.is_file() {
        std::fs::create_dir_all(dir)?;
        // Several decoders may start at once, and each must see a complete table.
        let part = tempfile::NamedTempFile::new_in(dir)?;
        std::fs::write(part.path(), table(k == "pq"))?;
        part.persist(&to).map_err(|e| e.error)?;
    }
    c.current_dir(dir);
    Ok(format!(",format=gbrp10le,lut3d={name}:interp=tetrahedral"))
}

/// Light on the screen for a signal, where 1 is white paper
fn hlg([r, g, b]: [f64; 3]) -> [f64; 3] {
    let scene = |v: f64| if v <= 0.5 { v * v / 3.0 } else { (((v - 0.559_910_73) / 0.178_832_77).exp() + 0.284_668_92) / 12.0 };
    let (r, g, b) = (scene(r), scene(g), scene(b));
    let k = (0.2627 * r + 0.678 * g + 0.0593 * b).powf(0.2) * PEAK;
    [r * k, g * k, b * k]
}
fn pq(v: f64) -> f64 {
    let p = v.powf(1.0 / 78.84375);
    ((p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p)).powf(1.0 / 0.1593017578125) * 10_000.0 / WHITE
}
/// Leaves dark and middle tones alone and bends the highlights, so that the brightest one just fits.
fn bend(x: f64) -> f64 {
    const KNEE: f64 = 0.6;
    if x <= KNEE {
        return x;
    }
    let (s, top) = ((x - KNEE) / (1.0 - KNEE), (PEAK - KNEE) / (1.0 - KNEE));
    (KNEE + (1.0 - KNEE) * s * (1.0 + s / (top * top)) / (1.0 + s)).min(1.0)
}
fn convert(v: [f64; 3], is_pq: bool) -> [f64; 3] {
    let [r, g, b] = if is_pq { v.map(pq) } else { hlg(v) };
    // BT.2020 to BT.709
    let c = [
        1.660_491 * r - 0.587_641 * g - 0.072_850 * b,
        -0.124_550 * r + 1.132_900 * g - 0.008_349 * b,
        -0.018_151 * r - 0.100_579 * g + 1.118_730 * b,
    ]
    .map(|x| x.max(0.0));
    // One factor for all three keeps the hue.
    let top = c[0].max(c[1]).max(c[2]);
    let k = if top > 0.0 { bend(top) / top } else { 0.0 };
    c.map(|x| (x * k).clamp(0.0, 1.0).powf(1.0 / 2.4))
}
fn table(is_pq: bool) -> String {
    let mut s = format!("LUT_3D_SIZE {SIZE}\n");
    let at = |i: usize| i as f64 / (SIZE - 1) as f64;
    for b in 0..SIZE {
        for g in 0..SIZE {
            for r in 0..SIZE {
                let [x, y, z] = convert([at(r), at(g), at(b)], is_pq);
                s.push_str(&format!("{x:.5} {y:.5} {z:.5}\n"));
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_brightness_ends_up_where_it_should() {
        // 75 % HLG and 58 % PQ are both white paper with 203 nits.
        assert!((hlg([0.75; 3])[1] - 1.0).abs() < 0.01, "{:?}", hlg([0.75; 3]));
        assert!((pq(0.5807) - 1.0).abs() < 0.01, "{}", pq(0.5807));
        assert!((hlg([1.0; 3])[0] - PEAK).abs() < 0.01);
        for q in [false, true] {
            assert_eq!(convert([0.0; 3], q), [0.0; 3]);
            let grey: Vec<f64> = (0..=100).map(|i| convert([i as f64 / 100.0; 3], q)[1]).collect();
            assert!(grey.is_sorted() && grey[100] > 0.999, "{grey:?}");
        }
    }
}
