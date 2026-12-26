//! Curves and `.cube` lookup tables

use crate::{
    defs::FILTERS,
    error::{Error, Result, invalid},
    model::Grade,
};
use std::collections::BTreeMap;

pub struct Lut {
    pub size: u32,
    pub rgba: Vec<f32>,
}
pub struct LoadedLut {
    pub size: u32,
    pub view: wgpu::TextureView,
}

/// Reads a 3D or 1D `.cube` file. A 1D table becomes a 3D one.
pub fn parse_cube(s: &str) -> Result<Lut> {
    let (mut n3, mut n1) = (0usize, 0usize);
    let (mut lo, mut hi) = ([0f32; 3], [1f32; 3]);
    let mut rows: Vec<[f32; 3]> = vec![];
    for line in s.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut w = l.split_whitespace();
        let first = w.next().unwrap_or("");
        let numbers = |w: std::str::SplitWhitespace| -> Vec<f32> { w.filter_map(|x| x.parse().ok()).collect() };
        match first {
            "TITLE" => {}
            "LUT_3D_SIZE" => n3 = numbers(w).first().map_or(0, |v| *v as usize),
            "LUT_1D_SIZE" => n1 = numbers(w).first().map_or(0, |v| *v as usize),
            "DOMAIN_MIN" | "DOMAIN_MAX" => {
                if let [a, b, c] = numbers(w)[..] {
                    *(if first == "DOMAIN_MIN" { &mut lo } else { &mut hi }) = [a, b, c];
                }
            }
            _ => {
                if first.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    continue;
                }
                match numbers(l.split_whitespace())[..] {
                    [a, b, c] if [a, b, c].iter().all(|v| v.is_finite()) => rows.push([a, b, c]),
                    _ => return invalid(format!("The LUT has a line that is not a color: {}", l.chars().take(40).collect::<String>())),
                }
                if rows.len() > 129 * 129 * 129 {
                    return invalid("The LUT is too large.");
                }
            }
        }
    }
    if lo != [0.0; 3] || hi != [1.0; 3] {
        return invalid("Only LUTs with the range from 0 to 1 are supported.");
    }
    if (2..=129).contains(&n3) && rows.len() == n3.pow(3) {
        return Ok(Lut { size: n3 as u32, rgba: rows.iter().flat_map(|r| [r[0], r[1], r[2], 1.0]).collect() });
    }
    if n1 >= 2 && rows.len() == n1 {
        let n = 33;
        let at = |i: usize, c: usize| {
            let x = i as f32 / (n - 1) as f32 * (n1 - 1) as f32;
            let k = (x as usize).min(n1 - 2);
            rows[k][c] + (rows[k + 1][c] - rows[k][c]) * (x - k as f32)
        };
        let mut rgba = vec![];
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    rgba.extend([at(r, 0), at(g, 1), at(b, 2), 1.0]);
                }
            }
        }
        return Ok(Lut { size: n as u32, rgba });
    }
    invalid("The LUT is incomplete: its size and the number of colors do not match.")
}

/// Monotone cubic through the points: smooth, and never beyond its neighbors
fn curve(p: &[[f64; 2]], x: f64) -> f64 {
    let mut p: Vec<[f64; 2]> = p.iter().copied().filter(|q| q[0].is_finite() && q[1].is_finite()).collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    p.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6);
    let n = p.len();
    if n == 0 {
        return x;
    }
    if x <= p[0][0] || n == 1 {
        return p[0][1];
    }
    if x >= p[n - 1][0] {
        return p[n - 1][1];
    }
    let d: Vec<f64> = p.windows(2).map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0])).collect();
    let slope = |i: usize| {
        if i == 0 {
            d[0]
        } else if i == n - 1 {
            d[n - 2]
        } else if d[i - 1] * d[i] <= 0.0 {
            0.0
        } else {
            2.0 / (1.0 / d[i - 1] + 1.0 / d[i])
        }
    };
    let i = p.partition_point(|q| q[0] <= x) - 1;
    let h = p[i + 1][0] - p[i][0];
    let t = (x - p[i][0]) / h;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * p[i][1]
        + (t3 - 2.0 * t2 + t) * h * slope(i)
        + (3.0 * t2 - 2.0 * t3) * p[i + 1][1]
        + (t3 - t2) * h * slope(i + 1)
}

pub fn curve_table(c: &BTreeMap<String, Vec<[f64; 2]>>) -> Vec<[f32; 4]> {
    let at = |k: &str, x: f64| c.get(k).map_or(x, |p| curve(p, x)).clamp(0.0, 1.0);
    (0..1024)
        .map(|i| {
            let m = at("master", i as f64 / 1023.0);
            [at("r", m) as f32, at("g", m) as f32, at("b", m) as f32, 1.0]
        })
        .collect()
}

/// Adds the filter to the values and curves of a grade. Curves of the user replace those of the filter.
pub fn with_filter(g: &Grade, amount: f64) -> Result<Grade> {
    let mut g = g.clone();
    let Some(id) = g.filter.take() else { return Ok(g) };
    let f = FILTERS.get(&id).ok_or_else(|| Error::Invalid(format!("The filter “{id}” is not known.")))?;
    let amount = (amount.clamp(0.0, 1.0) * 50.0).round() / 50.0;
    for (k, v) in &f.values {
        *g.values.entry(k.clone()).or_default() += v * amount;
    }
    if amount > 0.0 {
        for (k, p) in &f.curves {
            g.curves.entry(k.clone()).or_insert_with(|| p.iter().map(|q| [q[0], q[0] + (q[1] - q[0]) * amount]).collect());
        }
    }
    Ok(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_pass_through_their_points_without_overshoot() {
        let p = [[0.0, 0.1], [0.3, 0.1], [0.5, 0.8], [1.0, 1.0]];
        for q in p {
            assert!((curve(&p, q[0]) - q[1]).abs() < 1e-9);
        }
        for i in 0..=1000 {
            let y = curve(&p, i as f64 / 1000.0);
            assert!((0.1 - 1e-9..=1.0 + 1e-9).contains(&y));
        }
    }

    #[test]
    fn cube_files() {
        let id = "TITLE \"x\"\nLUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
        assert_eq!(parse_cube(id).unwrap().size, 2);
        assert!(parse_cube("LUT_3D_SIZE 2\n0 0 0\n").is_err());
        assert!(parse_cube("LUT_3D_SIZE 999\n0 0 0\n").is_err());
        assert_eq!(parse_cube("LUT_1D_SIZE 2\n0 0 0\n1 1 1\n").unwrap().size, 33);
        assert!(parse_cube("hello").is_err());
    }
}
