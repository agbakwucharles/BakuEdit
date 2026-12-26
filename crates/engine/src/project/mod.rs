//! Saving, opening, backups, recovery and portable archives

use crate::{
    db::{Db, now},
    error::{Error, Result, invalid},
    jobs::Handle,
    media::probe::fingerprint,
    model::{Media, Project},
    zipsafe::{Archive, PROJECT, Writer, safe_name},
};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

const KEEP_BACKUPS: usize = 20;

/// The way from the project folder to a file, with `/` on every system. None across drives.
pub fn relative(from: &Path, to: &Path) -> Option<String> {
    let (a, b): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if same == 0 || a.first() != b.first() || matches!(a.first(), Some(Component::Prefix(_))) && same < 2 {
        return None;
    }
    let mut out: Vec<String> = vec!["..".into(); a.len() - same];
    out.extend(b[same..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    Some(out.join("/"))
}

fn write_atomic(path: &Path, s: &str) -> Result<()> {
    use std::io::Write;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut t = tempfile::Builder::new().prefix(".bakuedit-").tempfile_in(dir)?;
    t.write_all(s.as_bytes())?;
    t.as_file().sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Temporary files are private. A saved project gets the usual permissions, or keeps those it had.
        let mode = std::fs::metadata(path).map_or(0o644, |m| m.permissions().mode());
        t.as_file().set_permissions(std::fs::Permissions::from_mode(mode))?;
    }
    t.persist(path).map_err(|e| Error::Io(e.error))?;
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub path: String,
    pub project: Project,
    /// Media that is neither at its old nor at its relative place
    pub missing: Vec<String>,
    /// Media whose content is not what it was
    pub changed: Vec<String>,
}

pub struct Files<'a> {
    pub db: &'a Db,
    /// Application data
    pub data: PathBuf,
}

impl Files<'_> {
    fn backups(&self, id: &str) -> PathBuf {
        self.data.join("backups").join(sanitize(id))
    }

    pub fn save(&self, p: &mut Project, path: &Path) -> Result<()> {
        p.validate()?;
        let path = &std::path::absolute(path)?;
        if path.is_file() {
            // Keep the previous version. A missing backup folder must not stop the user from saving.
            let dir = self.backups(&p.id);
            if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(path, dir.join(format!("{}.bakuedit", now())))) {
                log::warn!("no backup: {e}");
            }
            let mut old: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|f| f.path()).collect();
            old.sort();
            for f in old.iter().rev().skip(KEEP_BACKUPS) {
                drop(std::fs::remove_file(f));
            }
        }
        let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
        for m in &mut p.media {
            m.rel_path = if m.path.is_empty() { None } else { relative(&dir, Path::new(&m.path)) };
        }
        write_atomic(path, &serde_json::to_string_pretty(p)?)?;
        self.db.opened(
            &path.to_string_lossy(),
            &p.id,
            &p.name,
            &serde_json::json!({ "width": p.settings.width, "height": p.settings.height }),
        )?;
        self.discard(&p.id)
    }

    pub fn open(&self, path: &Path) -> Result<Opened> {
        let path = std::path::absolute(path)?;
        let s = std::fs::read_to_string(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound { Error::NotFound(format!("The project {}", path.display())) } else { e.into() }
        })?;
        let mut project = Project::parse(&s)?;
        let (missing, changed) = locate(&mut project, path.parent());
        self.db.opened(
            &path.to_string_lossy(),
            &project.id,
            &project.name,
            &serde_json::json!({ "width": project.settings.width, "height": project.settings.height }),
        )?;
        Ok(Opened { path: path.to_string_lossy().into_owned(), project, missing, changed })
    }

    /// Keeps unsaved work apart from the user's file.
    pub fn autosave(&self, p: &Project, path: Option<&str>) -> Result<()> {
        let dir = self.data.join("autosave");
        std::fs::create_dir_all(&dir)?;
        write_atomic(
            &dir.join(format!("{}.json", sanitize(&p.id))),
            &serde_json::to_string(&Autosave { path: path.map(Into::into), at: now(), project: serde_json::to_value(p)? })?,
        )
    }
    pub fn discard(&self, id: &str) -> Result<()> {
        let f = self.data.join("autosave").join(format!("{}.json", sanitize(id)));
        if f.is_file() { Ok(std::fs::remove_file(f)?) } else { Ok(()) }
    }
    /// Work that was not saved, because BakuEdit or the computer stopped
    pub fn recoverable(&self) -> Vec<Recovery> {
        let mut out: Vec<Recovery> = std::fs::read_dir(self.data.join("autosave"))
            .into_iter()
            .flatten()
            .flatten()
            // Not the unfinished file that is left when the computer stops during a write
            .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
            .filter_map(|f| {
                let a: Autosave = serde_json::from_str(&std::fs::read_to_string(f.path()).ok()?).ok()?;
                Some(Recovery {
                    id: a.project["id"].as_str()?.into(),
                    name: a.project["name"].as_str().unwrap_or("").into(),
                    path: a.path,
                    at: a.at,
                })
            })
            .collect();
        out.sort_by_key(|r| -r.at);
        out
    }
    pub fn recover(&self, id: &str) -> Result<Opened> {
        let f = self.data.join("autosave").join(format!("{}.json", sanitize(id)));
        let a: Autosave = serde_json::from_str(&std::fs::read_to_string(f)?)?;
        let mut project = Project::from_value(a.project)?;
        let (missing, changed) = locate(&mut project, a.path.as_deref().map(Path::new).and_then(Path::parent));
        Ok(Opened { path: a.path.unwrap_or_default(), project, missing, changed })
    }
    pub fn backup_list(&self, id: &str) -> Vec<(String, i64)> {
        let mut v: Vec<(String, i64)> = std::fs::read_dir(self.backups(id))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| Some((f.path().to_string_lossy().into_owned(), f.path().file_stem()?.to_str()?.parse().ok()?)))
            .collect();
        v.sort_by_key(|x| -x.1);
        v
    }
}

#[derive(Serialize, Deserialize)]
struct Autosave {
    path: Option<String>,
    at: i64,
    project: serde_json::Value,
}
#[derive(Clone, Debug, Serialize)]
pub struct Recovery {
    pub id: String,
    pub name: String,
    pub path: Option<String>,
    pub at: i64,
}

fn sanitize(id: &str) -> String {
    id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(80).collect()
}

/// Finds media again: beside the project first, then at the stored place.
fn locate(p: &mut Project, dir: Option<&Path>) -> (Vec<String>, Vec<String>) {
    let (mut missing, mut changed) = (vec![], vec![]);
    for m in p.media.iter_mut().filter(|m| m.placeholder.is_none()) {
        let near = dir.zip(m.rel_path.as_deref()).map(|(d, r)| normalize(&r.split('/').fold(d.to_path_buf(), |a, x| a.join(x))));
        if let Some(n) = near.filter(|n| n.is_file()) {
            m.path = n.to_string_lossy().into_owned();
        } else if !Path::new(&m.path).is_file() {
            missing.push(m.id.clone());
            continue;
        }
        if std::fs::metadata(&m.path).is_ok_and(|x| x.len() != m.size) {
            changed.push(m.id.clone());
        }
        if m.proxy.as_deref().is_some_and(|x| !Path::new(x).is_file()) {
            m.proxy = None;
        }
    }
    (missing, changed)
}
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// Looks for missing files by name and content below a folder.
pub fn relink(missing: &[Media], folder: &Path, h: &Handle) -> Result<Vec<(String, String)>> {
    let mut found: Vec<(String, String)> = vec![];
    let mut stack = vec![(folder.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, depth)) = stack.pop() {
        h.cancel.check()?;
        for f in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let (p, Ok(t)) = (f.path(), f.file_type()) else { continue };
            if t.is_dir() && depth < 12 && !f.file_name().to_string_lossy().starts_with('.') {
                stack.push((p, depth + 1));
                continue;
            }
            if !t.is_file() {
                continue;
            }
            seen += 1;
            if seen % 200 == 0 {
                h.detail(format!("{seen} files checked"));
            }
            let size = f.metadata().map_or(0, |m| m.len());
            // Renamed files are found by their content.
            for m in missing.iter().filter(|m| m.size == size && !found.iter().any(|x| x.0 == m.id)).collect::<Vec<_>>() {
                if fingerprint(&p).is_ok_and(|x| x.1 == m.fingerprint) {
                    found.push((m.id.clone(), p.to_string_lossy().into_owned()));
                }
            }
        }
        if found.len() == missing.len() {
            break;
        }
    }
    Ok(found)
}

#[derive(Clone, Debug, Serialize)]
pub struct Archived {
    pub path: String,
    pub files: usize,
    /// Assets that were left out because their license does not allow passing the file on
    pub restricted: Vec<String>,
}

/// One file with the project and its media
pub fn archive(p: &Project, to: &Path, h: &Handle) -> Result<Archived> {
    let mut p = p.clone();
    p.validate()?;
    let mut restricted = vec![];
    let mut w = Writer::create(to)?;
    let total: u64 = p.media.iter().map(|m| m.size).sum::<u64>().max(1);
    let (mut done, mut files) = (0, 0);
    for (i, m) in p.media.iter_mut().enumerate() {
        m.proxy = None;
        if m.placeholder.is_some() {
            continue;
        }
        if m.asset.as_ref().is_some_and(|a| !a.redistribution) {
            restricted.push(m.name.clone());
            m.path.clear();
            m.rel_path = None;
            continue;
        }
        let from = PathBuf::from(&m.path);
        if !from.is_file() {
            drop(std::fs::remove_file(to.with_extension("part")));
            return Err(Error::NotFound(format!("The media file {}", from.display())));
        }
        let clean: String =
            m.name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ') { c } else { '_' }).collect();
        let clean = clean.trim_matches(['.', ' ']).to_string();
        let name = format!("media/{:03}-{}", i + 1, if clean.is_empty() { "file" } else { &clean });
        h.progress(done as f64 / total as f64, format!("Packing {}", m.name));
        if let Err(e) = w.file(&name, &from, &h.cancel) {
            drop(w);
            drop(std::fs::remove_file(to.with_extension("part")));
            return Err(e);
        }
        done += m.size;
        files += 1;
        m.path.clear();
        m.rel_path = Some(name);
    }
    w.text("project.bakuedit", &serde_json::to_string_pretty(&p)?)?;
    w.text("CREDITS.txt", &crate::library::attribution(&p))?;
    w.finish()?;
    Ok(Archived { path: to.to_string_lossy().into_owned(), files, restricted })
}

/// Unpacks an archive into a new folder and returns the path of the project in it.
pub fn unarchive(from: &Path, folder: &Path, h: &Handle) -> Result<PathBuf> {
    let mut z = Archive::open(from, PROJECT, &["*"])?;
    let text = z.text("project.bakuedit")?;
    let p = Project::parse(&text)?;
    let name = sanitize_name(&p.name);
    let mut dir = folder.join(&name);
    let mut n = 2;
    while dir.exists() {
        dir = folder.join(format!("{name} {n}"));
        n += 1;
    }
    std::fs::create_dir_all(dir.join("media"))?;
    let list: Vec<String> = p.media.iter().filter_map(|m| m.rel_path.clone()).collect();
    let r = (|| {
        for (i, f) in list.iter().enumerate() {
            h.cancel.check()?;
            h.progress(i as f64 / list.len() as f64, format!("Unpacking {f}"));
            if !f.starts_with("media/") {
                return invalid("The archive refers to a file outside of its media folder.");
            }
            z.extract(f, &dir.join(safe_name(f)?))?;
        }
        let file = dir.join(format!("{name}.bakuedit"));
        write_atomic(&file, &text)?;
        Ok(file)
    })();
    if r.is_err() {
        drop(std::fs::remove_dir_all(&dir));
    }
    r
}

pub fn sanitize_name(s: &str) -> String {
    let c: String = s.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c }).take(80).collect();
    let c = c.trim_matches(['.', ' ']).to_string();
    if c.is_empty() { "Project".into() } else { c }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths() {
        if cfg!(unix) {
            assert_eq!(relative(Path::new("/a/b"), Path::new("/a/c/d.mp4")).unwrap(), "../c/d.mp4");
            assert_eq!(relative(Path::new("/a/b"), Path::new("/a/b/d.mp4")).unwrap(), "d.mp4");
            assert_eq!(normalize(Path::new("/a/b/../c/./d")), Path::new("/a/c/d"));
        }
        assert_eq!(sanitize_name("a/b:c. "), "a-b-c");
        assert_eq!(sanitize_name("../.."), "-");
    }
}
