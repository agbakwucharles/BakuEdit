//! Reusable projects with slots for media and text. `docs/TEMPLATE_FORMAT.md` describes the files.
//!
//! A template is data. It cannot contain scripts, commands or absolute paths.

use crate::{
    error::{Result, invalid},
    jobs::Cancel,
    model::{MediaKind, Project},
    zipsafe::{Archive, PACK, Writer, safe_name},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "bakuedit-template";
const FILES: [&str; 18] =
    ["json", "txt", "png", "jpg", "jpeg", "webp", "svg", "mp4", "webm", "mov", "ogg", "wav", "mp3", "flac", "m4a", "cube", "ttf", "otf"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Template {
    pub format: String,
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub tags: Vec<String>,
    pub author: String,
    pub version: String,
    pub license: String,
    /// Moment that the thumbnail shows, in ticks
    pub poster: i64,
    /// Music that fits, by category and mood
    pub audio: AudioHint,
    pub project: Project,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioHint {
    pub categories: Vec<String>,
    pub moods: Vec<String>,
    pub bpm: Option<[f64; 2]>,
}

const BUILT_IN: &str = include_str!("../../../templates/builtin.json");
pub static ALL: std::sync::LazyLock<Vec<Template>> =
    std::sync::LazyLock::new(|| serde_json::from_str(BUILT_IN).expect("built-in templates"));

impl Template {
    /// Everything a template must fulfill, whoever made it
    pub fn check(&self) -> Result<()> {
        if self.format != FORMAT || self.format_version != 1 {
            return invalid("This is not a template that this BakuEdit can read.");
        }
        if self.id.is_empty() || self.id.len() > 80 || !self.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return invalid("The identifier of the template is not valid.");
        }
        if self.name.trim().is_empty() || self.author.trim().is_empty() || self.license.trim().is_empty() || self.version.trim().is_empty()
        {
            return invalid("A template needs a name, an author, a version and a license.");
        }
        self.project.validate()?;
        let slots = self.project.media.iter().any(|m| m.placeholder.is_some());
        let fields = self.project.sequences.iter().flat_map(|q| &q.tracks).flat_map(|t| &t.clips).any(|c| c.field.is_some());
        if !slots && !fields {
            return invalid("The template has nothing to replace. Mark at least one media slot or text field.");
        }
        for m in &self.project.media {
            if m.placeholder.is_none() && m.asset.is_none() {
                safe_name(&m.path)?;
                if !m.path.starts_with("media/") {
                    return invalid(format!("“{}” must lie in the media folder of the template.", m.name));
                }
            }
        }
        for g in
            self.project.sequences.iter().flat_map(|q| &q.tracks).flat_map(|t| &t.clips).filter_map(|c| c.grade.as_ref()?.lut.as_deref())
        {
            safe_name(g)?;
        }
        if self.project.root_sequence()?.duration() <= 0 {
            return invalid("The template is empty.");
        }
        Ok(())
    }
}

/// Saves a project as a template package. Media without a slot travels along if its license allows it.
pub fn export(t: &Template, to: &Path, cancel: &Cancel) -> Result<()> {
    let mut t = t.clone();
    t.format = FORMAT.into();
    t.format_version = 1;
    let mut files: Vec<(String, PathBuf)> = vec![];
    for (i, m) in t.project.media.iter_mut().enumerate() {
        m.proxy = None;
        m.rel_path = None;
        if m.placeholder.is_some() {
            // The slot remembers its shape, not the file of the person who made the template.
            m.path.clear();
            m.fingerprint.clear();
            m.size = 0;
            m.beats.clear();
            continue;
        }
        if m.asset.is_some() {
            // Referenced by identifier, so that a shared song is not copied into every template
            m.path.clear();
            continue;
        }
        let from = PathBuf::from(&m.path);
        let ext = crate::media::probe::extension(&from);
        if !FILES.contains(&ext.as_str()) {
            return invalid(format!("Files like “{}” cannot be part of a template. Make it a slot instead.", m.name));
        }
        m.path = format!("media/{:03}.{ext}", i + 1);
        files.push((m.path.clone(), from));
    }
    for c in t.project.sequences.iter_mut().flat_map(|q| &mut q.tracks).flat_map(|t| &mut t.clips) {
        c.cutout = None;
        if let Some(l) = c.grade.as_mut().and_then(|g| g.lut.as_mut()) {
            let from = PathBuf::from(&l);
            *l = format!("media/lut-{}.cube", files.len());
            files.push((l.clone(), from));
        }
    }
    t.check()?;
    let mut w = Writer::create(to)?;
    w.text("template.json", &serde_json::to_string_pretty(&t)?)?;
    for (n, f) in &files {
        w.file(n, f, cancel)?;
    }
    w.finish()
}

/// Checks a package completely and unpacks it into `dir/<id>`.
pub fn install(from: &Path, dir: &Path, cancel: &Cancel) -> Result<(Template, PathBuf)> {
    let mut z = Archive::open(from, PACK, &FILES)?;
    let t: Template = serde_json::from_str(&z.text("template.json")?)?;
    t.check()?;
    let home = dir.join(&t.id);
    let stage = dir.join(format!(".stage-{}", uuid::Uuid::new_v4().simple()));
    let r = (|| {
        std::fs::create_dir_all(&stage)?;
        for n in z.names().into_iter().filter(|n| n.starts_with("media/") && !n.ends_with('/')) {
            cancel.check()?;
            z.extract(&n, &stage.join(safe_name(&n)?))?;
        }
        for m in t.project.media.iter().filter(|m| m.placeholder.is_none() && m.asset.is_none()) {
            let p = stage.join(safe_name(&m.path)?);
            let real = crate::media::probe::probe(&p)?;
            if real.kind != m.kind && !(real.kind == MediaKind::Image && m.kind == MediaKind::Svg) {
                return invalid(format!("“{}” is not the kind of file that the template describes.", m.name));
            }
        }
        std::fs::write(stage.join("template.json"), serde_json::to_string(&t)?)?;
        if home.exists() {
            std::fs::remove_dir_all(&home)?;
        }
        Ok(std::fs::rename(&stage, &home)?)
    })();
    if r.is_err() {
        drop(std::fs::remove_dir_all(&stage));
    }
    r.map(|_| (t, home))
}

/// Reads an installed template and points its media to the unpacked files.
pub fn load(home: &Path) -> Result<Template> {
    let mut t: Template = serde_json::from_str(&std::fs::read_to_string(home.join("template.json"))?)?;
    t.check()?;
    let place = |p: &str| -> Result<String> { Ok(home.join(safe_name(p)?).to_string_lossy().into_owned()) };
    for m in t.project.media.iter_mut().filter(|m| m.placeholder.is_none() && m.asset.is_none()) {
        m.path = place(&m.path)?;
    }
    for c in t.project.sequences.iter_mut().flat_map(|q| &mut q.tracks).flat_map(|t| &mut t.clips) {
        if let Some(l) = c.grade.as_mut().and_then(|g| g.lut.as_mut()) {
            *l = place(l)?;
        }
    }
    Ok(t)
}
