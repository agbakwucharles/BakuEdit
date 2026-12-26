//! Archives from other people: packs, templates and portable projects.
//!
//! Every name is checked, only listed file types are allowed, and sizes are counted while reading, because the
//! sizes in the archive may lie.

use crate::error::{Error, Result, invalid};
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[derive(Clone, Copy)]
pub struct Limits {
    pub entries: usize,
    pub file: u64,
    pub total: u64,
    /// Allowed relation of content to compressed size
    pub ratio: u64,
}
pub const PACK: Limits = Limits { entries: 5000, file: 512 << 20, total: 8 << 30, ratio: 200 };
pub const PROJECT: Limits = Limits { entries: 50_000, file: 1 << 40, total: 4 << 40, ratio: 200 };
const JSON: u64 = 64 << 20;

/// A relative path with plain names only
pub fn safe_name(n: &str) -> Result<PathBuf> {
    let bad = n.is_empty()
        || n.len() > 400
        || n.starts_with('/')
        || n.contains(['\\', ':', '\0', '<', '>', '"', '|', '?', '*'])
        || n.chars().any(char::is_control)
        || n.trim_end_matches('/').split('/').any(|p| {
            let stem = p.split('.').next().unwrap_or("").to_ascii_uppercase();
            p.is_empty()
                || p == "."
                || p == ".."
                || p.ends_with(['.', ' '])
                || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit())
        });
    if bad {
        invalid(format!("The archive contains the unsafe name “{}”.", n.chars().take(80).collect::<String>()))
    } else {
        Ok(n.split('/').collect())
    }
}

pub struct Archive {
    zip: ZipArchive<File>,
    limits: Limits,
    read: u64,
}
impl Archive {
    /// Checks every entry before anything is read.
    pub fn open(p: &Path, limits: Limits, allowed: &[&str]) -> Result<Archive> {
        let mut zip = ZipArchive::new(File::open(p)?).map_err(|_| Error::Invalid("The file is not a valid archive.".into()))?;
        if zip.len() > limits.entries {
            return invalid("The archive contains too many files.");
        }
        let mut total = 0u64;
        let mut seen = std::collections::HashSet::new();
        for i in 0..zip.len() {
            let f = zip.by_index_raw(i)?;
            let name = f.name()?.into_owned();
            safe_name(&name)?;
            if f.is_symlink() || f.encrypted() {
                return invalid("The archive contains links or encrypted files, which are not allowed.");
            }
            if !seen.insert(name.to_lowercase()) {
                return invalid("The archive contains the same name twice.");
            }
            if f.is_dir() {
                continue;
            }
            let ext = name.rsplit_once('.').map_or("", |x| x.1).to_ascii_lowercase();
            if !allowed.contains(&"*") && !allowed.contains(&ext.as_str()) {
                return invalid(format!("The archive contains “{}”, a kind of file that does not belong in it.", name));
            }
            total = total.saturating_add(f.size());
            if f.size() > limits.file
                || total > limits.total
                || f.size() > f.compressed_size().saturating_mul(limits.ratio).saturating_add(1 << 20)
            {
                return invalid("The content of the archive is suspiciously large.");
            }
        }
        Ok(Archive { zip, limits, read: 0 })
    }
    pub fn names(&self) -> Vec<String> {
        self.zip.file_names().filter_map(|n| Some(n.ok()?.into_owned())).collect()
    }
    pub fn has(&self, n: &str) -> bool {
        self.zip.index_for_name(n).is_some()
    }
    fn copy(&mut self, n: &str, out: &mut dyn Write, limit: u64) -> Result<u64> {
        let f = self.zip.by_name(n).map_err(|_| Error::NotFound(format!("“{n}” in the archive")))?;
        let k = std::io::copy(&mut f.take(limit + 1), out)?;
        self.read += k;
        if k > limit || self.read > self.limits.total {
            return invalid("The content of the archive is larger than it claims.");
        }
        Ok(k)
    }
    pub fn text(&mut self, n: &str) -> Result<String> {
        let mut b = vec![];
        self.copy(n, &mut b, JSON)?;
        String::from_utf8(b).map_err(|_| Error::Invalid(format!("“{n}” is not text.")))
    }
    pub fn bytes(&mut self, n: &str, limit: u64) -> Result<Vec<u8>> {
        let mut b = vec![];
        self.copy(n, &mut b, limit)?;
        Ok(b)
    }
    /// Writes one entry to `to`, a path chosen by the caller.
    pub fn extract(&mut self, n: &str, to: &Path) -> Result<u64> {
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut f = File::create(to)?;
        let limit = self.limits.file;
        let r = self.copy(n, &mut f, limit);
        if r.is_err() {
            drop(f);
            drop(std::fs::remove_file(to));
        }
        r
    }
}

pub struct Writer {
    zip: ZipWriter<File>,
    part: PathBuf,
    target: PathBuf,
}
impl Writer {
    pub fn create(target: &Path) -> Result<Writer> {
        let part = target.with_extension("part");
        Ok(Writer { zip: ZipWriter::new(File::create(&part)?), part, target: target.into() })
    }
    pub fn text(&mut self, n: &str, s: &str) -> Result<()> {
        // A fixed date makes equal content give equal archives.
        self.zip.start_file(n, SimpleFileOptions::default().compression_method(CompressionMethod::Deflated))?;
        Ok(self.zip.write_all(s.as_bytes())?)
    }
    pub fn file(&mut self, n: &str, from: &Path, cancel: &crate::jobs::Cancel) -> Result<()> {
        self.zip.start_file(n, SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true))?;
        let mut f = File::open(from)?;
        let mut b = vec![0; 1 << 20];
        loop {
            cancel.check()?;
            let k = f.read(&mut b)?;
            if k == 0 {
                return Ok(());
            }
            self.zip.write_all(&b[..k])?;
        }
    }
    pub fn finish(self) -> Result<()> {
        self.zip.finish()?.sync_all()?;
        Ok(std::fs::rename(&self.part, &self.target)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip(entries: &[(&str, &[u8])]) -> tempfile::NamedTempFile {
        let f = tempfile::NamedTempFile::new().unwrap();
        let mut z = ZipWriter::new(f.reopen().unwrap());
        for (n, b) in entries {
            z.start_file(*n, SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
        f
    }

    #[test]
    fn unsafe_names_are_refused() {
        for n in [
            "../evil.json",
            "/etc/x.json",
            "a/../../b.json",
            "C:x.json",
            "a\\b.json",
            "a//b.json",
            "con.json",
            "x\u{0}.json",
            "a/./b.json",
            "trail. /x.json",
            "",
        ] {
            assert!(safe_name(n).is_err(), "{n:?}");
        }
        assert!(safe_name("audio/rain-01.ogg").is_ok());
        for n in ["../evil.json", "/abs.json", "a\\b.json"] {
            assert!(Archive::open(zip(&[(n, b"x")]).path(), PACK, &["json"]).is_err(), "{n}");
        }
    }

    #[test]
    fn bombs_types_and_duplicates_are_refused() {
        assert!(Archive::open(zip(&[("a.json", &vec![0u8; 30 << 20])]).path(), PACK, &["json"]).is_err());
        assert!(Archive::open(zip(&[("run.sh", b"x")]).path(), PACK, &["json"]).is_err());
        assert!(Archive::open(zip(&[("a.json", b"x"), ("A.json", b"x")]).path(), PACK, &["json"]).is_err());
        let f = zip(&[("a.json", b"{}"), ("b.ogg", b"12345")]);
        let mut a = Archive::open(f.path(), PACK, &["json", "ogg"]).unwrap();
        assert_eq!(a.text("a.json").unwrap(), "{}");
        assert!(a.bytes("b.ogg", 3).is_err());
        assert!(a.text("missing.json").is_err());
        std::fs::write(f.path(), b"not a zip").unwrap();
        assert!(Archive::open(f.path(), PACK, &["json"]).is_err());
    }
}
