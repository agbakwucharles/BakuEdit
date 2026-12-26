//! Sound: decoded once into plain samples on disk, then mixed by the same code for the preview and the export.
pub mod analyze;
pub mod mixer;
pub mod output;
pub mod store;

pub const RATE: u32 = 48_000;
/// Left and right
pub type Sample = [f32; 2];

pub fn db(v: f64) -> f64 {
    10f64.powf(v / 20.0)
}
