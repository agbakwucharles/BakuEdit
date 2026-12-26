//! Time on the timeline.
//!
//! One tick is 1/705,600,000 of a second. Every common frame rate, the NTSC rates included, and every common sample
//! rate divide it exactly, so positions are integers and never drift. The values stay below 2^53 for 147 days,
//! so JavaScript handles them without loss.

use serde::{Deserialize, Serialize};

pub type Ticks = i64;
pub const TICKS_PER_SECOND: Ticks = 705_600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rate {
    pub num: u32,
    pub den: u32,
}

impl Default for Rate {
    fn default() -> Self {
        Rate { num: 30, den: 1 }
    }
}

impl Rate {
    pub fn new(num: u32, den: u32) -> Self {
        Rate { num, den }
    }
    pub fn is_valid(self) -> bool {
        self.num > 0 && self.den > 0 && self.as_f64() <= 1000.0 && self.as_f64() >= 0.01
    }
    pub fn as_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
    /// Start of a frame, rounded to the nearest tick for unusual rates.
    pub fn frame_to_ticks(self, frame: i64) -> Ticks {
        let n = frame as i128 * TICKS_PER_SECOND as i128 * self.den as i128;
        div_round(n, self.num as i128) as i64
    }
    /// The frame that is on screen at `t`.
    pub fn ticks_to_frame(self, t: Ticks) -> i64 {
        let n = t as i128 * self.num as i128;
        let d = TICKS_PER_SECOND as i128 * self.den as i128;
        // Half a tick of tolerance, because the start of a frame may have been rounded down.
        (2 * n + self.num as i128).div_euclid(2 * d) as i64
    }
    /// Number of frames that cover `t`.
    pub fn frames_in(self, t: Ticks) -> i64 {
        let f = self.ticks_to_frame(t);
        if self.frame_to_ticks(f) >= t { f } else { f + 1 }
    }
    /// Parses FFmpeg's `30000/1001`. Unknown rates come as `0/0`.
    pub fn parse(s: &str) -> Option<Rate> {
        let (a, b) = s.split_once('/').unwrap_or((s, "1"));
        let r = match (a.parse(), b.parse()) {
            (Ok(num), Ok(den)) => Rate { num, den },
            _ => {
                let f: f64 = s.parse().ok()?;
                Rate { num: (f * 1000.0).round() as u32, den: 1000 }
            }
        };
        r.is_valid().then_some(r)
    }
}

fn div_round(n: i128, d: i128) -> i128 {
    (2 * n + d).div_euclid(2 * d)
}

pub fn seconds(t: Ticks) -> f64 {
    t as f64 / TICKS_PER_SECOND as f64
}
pub fn from_seconds(s: f64) -> Ticks {
    (s * TICKS_PER_SECOND as f64).round() as Ticks
}
pub fn to_samples(t: Ticks, rate: u32) -> i64 {
    div_round(t as i128 * rate as i128, TICKS_PER_SECOND as i128) as i64
}
pub fn from_samples(n: i64, rate: u32) -> Ticks {
    div_round(n as i128 * TICKS_PER_SECOND as i128, rate as i128) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_rates_are_exact() {
        for (num, den) in [(24, 1), (25, 1), (30, 1), (50, 1), (60, 1), (120, 1), (24000, 1001), (30000, 1001), (60000, 1001)] {
            let r = Rate::new(num, den);
            assert_eq!(TICKS_PER_SECOND as i128 * den as i128 % num as i128, 0, "{num}/{den}");
            for f in [0, 1, 7, 1000, 1_000_003, 10_000_000] {
                let t = r.frame_to_ticks(f);
                assert_eq!(r.ticks_to_frame(t), f);
                assert_eq!(r.ticks_to_frame(t + 1), f);
                if f > 0 {
                    assert_eq!(r.ticks_to_frame(t - 1), f - 1);
                }
            }
        }
        for sr in [44100, 48000, 96000] {
            assert_eq!(TICKS_PER_SECOND % sr, 0);
        }
    }

    #[test]
    fn unusual_rates_round_trip() {
        let r = Rate::new(23, 7);
        for f in 0..5000 {
            assert_eq!(r.ticks_to_frame(r.frame_to_ticks(f)), f);
        }
        assert_eq!(Rate::parse("30000/1001"), Some(Rate::new(30000, 1001)));
        assert_eq!(Rate::parse("0/0"), None);
        assert_eq!(Rate::parse("12.5"), Some(Rate::new(12500, 1000)));
    }
}
