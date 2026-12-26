//! The engine of BakuEdit: timeline model, compositor, audio, export, assets and local analysis.
//!
//! It knows nothing about windows or Tauri. The desktop app, the command line tool and the tests all use the
//! same code, so what the preview shows is what an export contains.

pub mod ai;
pub mod anim;
pub mod api;
pub mod audio;
pub mod captions;
pub mod db;
pub mod defs;
pub mod error;
pub mod export;
pub mod ffmpeg;
pub mod gpu;
pub mod jobs;
pub mod library;
pub mod media;
pub mod model;
pub mod player;
pub mod project;
pub mod record;
pub mod scene;
pub mod shape;
pub mod template;
pub mod text;
pub mod time;
pub mod zipsafe;
