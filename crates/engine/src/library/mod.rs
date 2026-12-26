//! Music, sound effects and other assets: the catalog, packs, downloads and credits.
//! `docs/AUDIO_CATALOG_FORMAT.md` and `docs/ASSET_PACK_FORMAT.md` describe the files.

pub mod download;

use crate::{
    db::{Db, now},
    error::{Error, Result, invalid},
    jobs::{Cancel, Handle},
    media::probe::hex,
    model::{Animations, Effect, Grade, Keyframe, Project, Text, Transform},
    zipsafe::{Archive, PACK, Writer, safe_name},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
    path::{Path, PathBuf},
};

pub const CATALOG_FORMAT: &str = "bakuedit-catalog";
pub const PACK_FORMAT: &str = "bakuedit-pack";
pub const KINDS: [&str; 6] = ["music", "sfx", "ambience", "transition", "lut", "preset"];
const FILES: [&str; 10] = ["json", "txt", "md", "ogg", "wav", "mp3", "flac", "m4a", "cube", "jpg"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct License {
    /// SPDX identifier, or a name for other terms
    pub id: String,
    pub url: String,
    pub commercial: bool,
    /// Whether the file itself may be passed on
    pub redistribution: bool,
    /// Text that must be shown. Empty when none is required.
    pub attribution: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Asset {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub moods: Vec<String>,
    pub tags: Vec<String>,
    pub instruments: Vec<String>,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    /// Seconds
    pub duration: f64,
    pub format: String,
    pub size: u64,
    pub sha256: String,
    /// Name in the pack and below the address of the catalog
    pub file: String,
    pub author: String,
    /// Where it comes from and how it was made
    pub source: String,
    pub license: License,
    pub pack: String,
    /// Coarse waveform from 0 to 99, to show before a download
    pub preview: Vec<u8>,
    pub loudness: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pack {
    pub format: String,
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    /// Set in a catalog, absent inside the pack itself
    pub file: String,
    pub size: u64,
    pub sha256: String,
    /// Complete entries inside a pack, identifiers in a catalog
    pub assets: Vec<Asset>,
    pub asset_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Catalog {
    pub format: String,
    pub format_version: u32,
    pub name: String,
    pub updated: String,
    pub packs: Vec<Pack>,
    pub assets: Vec<Asset>,
}

/// A preset that someone passes on: `{"format":"bakuedit-preset","kind":"look","name":"…","body":{…}}`
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shared {
    pub format: String,
    pub kind: String,
    pub name: String,
    pub body: serde_json::Value,
}
/// What the body may hold. Everything else is refused.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct Body {
    effects: Vec<Effect>,
    grade: Option<Grade>,
    #[serde(rename = "text")]
    _text: Option<Text>,
    #[serde(rename = "animations")]
    _animations: Animations,
    keyframes: BTreeMap<String, Vec<Keyframe>>,
    #[serde(rename = "transform")]
    _transform: Option<Transform>,
}
impl Shared {
    pub const FORMAT: &str = "bakuedit-preset";
    pub fn parse(s: &str) -> Result<Shared> {
        let p: Shared = serde_json::from_str(s)?;
        if p.format != Shared::FORMAT
            || !matches!(p.kind.as_str(), "look" | "text" | "animation")
            || p.name.trim().is_empty()
            || p.name.len() > 200
        {
            return invalid("This is not a preset that this BakuEdit can read.");
        }
        let b: Body = serde_json::from_value(p.body.clone())?;
        if b.grade.is_some_and(|g| g.lut.is_some()) {
            return invalid("A preset cannot refer to a file on the computer of its author. Share the color table itself.");
        }
        if let Some(e) = b.effects.iter().find(|e| !crate::defs::EFFECTS.contains_key(&e.kind)) {
            return invalid(format!("The preset “{}” uses the effect “{}”, which this version does not have.", p.name, e.kind));
        }
        if b.keyframes.values().any(|k| !k.is_sorted_by(|a, b| a.t < b.t)) {
            return invalid(format!("The preset “{}” has keyframes out of order.", p.name));
        }
        Ok(p)
    }
}
/// Reads color tables and presets completely, because a checksum only says that a file arrived unchanged.
fn check_content(a: &Asset, f: &Path) -> Result<()> {
    match a.kind.as_str() {
        "lut" => crate::scene::parse_cube(&std::fs::read_to_string(f)?).map(drop),
        "preset" => Shared::parse(&std::fs::read_to_string(f)?).map(drop),
        _ => Ok(()),
    }
}

fn check_id(s: &str) -> Result<()> {
    let ok = !s.is_empty()
        && s.len() <= 80
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.' | b'_'))
        && !s.starts_with('.')
        && !s.contains("..");
    if ok {
        Ok(())
    } else {
        invalid(format!(
            "“{}” is not a valid identifier. Use lower-case letters, digits and dashes.",
            s.chars().take(80).collect::<String>()
        ))
    }
}
fn check_sha(s: &str) -> Result<()> {
    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) { Ok(()) } else { invalid("A checksum is missing or malformed.") }
}

impl Asset {
    pub fn check(&self) -> Result<()> {
        check_id(&self.id)?;
        let fail = |m: &str| invalid(format!("Asset {}: {m}", self.id));
        if self.name.trim().is_empty() || self.name.len() > 200 {
            return fail("the name is missing or too long.");
        }
        if !KINDS.contains(&self.kind.as_str()) {
            return fail("the kind is not known.");
        }
        safe_name(&self.file)?;
        check_sha(&self.sha256)?;
        let audio = !matches!(self.kind.as_str(), "lut" | "preset");
        if audio && !(self.duration.is_finite() && self.duration > 0.0) {
            return fail("the duration is missing.");
        }
        if self.size == 0 || self.size > PACK.file {
            return fail("the size is missing or too large.");
        }
        let ext = self.file.rsplit_once('.').map_or("", |x| x.1);
        if audio != matches!(ext, "ogg" | "wav" | "mp3" | "flac" | "m4a") || !FILES.contains(&ext) {
            return fail("the file type does not fit its kind.");
        }
        if self.license.id.trim().is_empty() || self.author.trim().is_empty() || self.source.trim().is_empty() {
            return fail("author, license and source are required.");
        }
        if self.bpm.is_some_and(|b| !(20.0..=400.0).contains(&b)) {
            return fail("the tempo is not plausible.");
        }
        Ok(())
    }
}

impl Catalog {
    pub fn parse(s: &str) -> Result<Catalog> {
        let c: Catalog = serde_json::from_str(s)?;
        if c.format != CATALOG_FORMAT {
            return invalid("This is not a BakuEdit catalog.");
        }
        if c.format_version != 1 {
            return invalid("The catalog uses a newer format. Update BakuEdit to read it.");
        }
        let mut ids = HashSet::new();
        for a in &c.assets {
            a.check()?;
            if !ids.insert(&a.id) {
                return invalid(format!("The catalog lists {} twice.", a.id));
            }
        }
        for p in &c.packs {
            check_id(&p.id)?;
            check_sha(&p.sha256)?;
            safe_name(&p.file)?;
            if let Some(x) = p.asset_ids.iter().find(|x| !ids.contains(x)) {
                return invalid(format!("Pack {} lists {x}, which is not in the catalog.", p.id));
            }
        }
        Ok(c)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(flatten)]
    pub asset: Asset,
    /// Local file when it is installed
    pub path: Option<String>,
    /// Address of the catalog it can be downloaded from
    pub remote: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEntry {
    #[serde(flatten)]
    pub pack: Pack,
    pub installed: Option<String>,
    pub update: bool,
    pub remote: Option<String>,
    pub bytes: u64,
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub assets: Vec<Entry>,
    pub packs: Vec<PackEntry>,
    pub catalog: Option<String>,
    pub fetched: Option<i64>,
}

pub struct Library<'a> {
    pub db: &'a Db,
    pub dir: PathBuf,
}

pub fn sha256_file(p: &Path, cancel: &Cancel) -> Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut b = vec![0; 1 << 20];
    loop {
        cancel.check()?;
        let n = f.read(&mut b)?;
        if n == 0 {
            return Ok(hex(&h.finalize()));
        }
        h.update(&b[..n]);
    }
}

impl Library<'_> {
    pub fn installed(&self) -> Result<Vec<(Asset, PathBuf)>> {
        let r =
            self.db.rows("SELECT info, path FROM assets ORDER BY added", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(r.into_iter().filter_map(|(i, p)| Some((serde_json::from_str(&i).ok()?, PathBuf::from(p)))).collect())
    }

    /// Installed assets and those of the catalog that was fetched last
    pub fn list(&self) -> Result<Listing> {
        let mut out = Listing::default();
        let mut have = HashMap::new();
        let mut bytes: HashMap<String, u64> = HashMap::new();
        for (a, p) in self.installed()? {
            *bytes.entry(a.pack.clone()).or_default() += a.size;
            have.insert(a.id.clone(), out.assets.len());
            out.assets.push(Entry { path: p.is_file().then(|| p.to_string_lossy().into_owned()), asset: a, remote: None });
        }
        for (info, version) in
            self.db.rows("SELECT info, version FROM packs ORDER BY added", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        {
            let pack: Pack = serde_json::from_str(&info)?;
            let b = bytes.get(&pack.id).copied().unwrap_or(0);
            out.packs.push(PackEntry { pack, installed: Some(version), update: false, remote: None, bytes: b });
        }
        let url: Option<String> = self.db.get("catalogUrl")?;
        let Some(url) = url.filter(|u| !u.is_empty()) else { return Ok(out) };
        let row = self
            .db
            .rows("SELECT body, fetched FROM catalogs WHERE url = ?1", [&url], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        if let Some((body, at)) = row.into_iter().next() {
            let c = Catalog::parse(&body)?;
            for a in c.assets {
                match have.get(&a.id) {
                    Some(i) => out.assets[*i].remote = Some(url.clone()),
                    None => out.assets.push(Entry { asset: a, path: None, remote: Some(url.clone()) }),
                }
            }
            for p in c.packs {
                match out.packs.iter_mut().find(|q| q.pack.id == p.id) {
                    Some(q) => {
                        q.update = newer(&p.version, q.installed.as_deref().unwrap_or("0"));
                        q.remote = Some(url.clone());
                        q.pack = p;
                    }
                    None => out.packs.push(PackEntry { bytes: 0, installed: None, update: false, remote: Some(url.clone()), pack: p }),
                }
            }
            out.catalog = Some(url);
            out.fetched = Some(at);
        }
        Ok(out)
    }

    /// Downloads and checks the list of assets. Only this and explicit downloads use the network.
    pub fn fetch_catalog(&self, url: &str, cancel: &Cancel) -> Result<usize> {
        let s = download::text(url, 32 << 20, cancel)?;
        let c = Catalog::parse(&s)?;
        self.db.exec(
            "INSERT INTO catalogs VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET fetched = excluded.fetched, body = excluded.body",
            params![url, now(), s],
        )?;
        self.db.set("catalogUrl", &url)?;
        Ok(c.assets.len())
    }

    fn remote(&self) -> Result<(String, Catalog)> {
        let url: String = self.db.get("catalogUrl")?.ok_or_else(|| Error::NotFound("An online catalog".into()))?;
        let body = self
            .db
            .rows("SELECT body FROM catalogs WHERE url = ?1", [&url], |r| r.get::<_, String>(0))?
            .into_iter()
            .next()
            .ok_or_else(|| Error::NotFound("The online catalog".into()))?;
        Ok((url, Catalog::parse(&body)?))
    }

    fn store(&self, a: &Asset, path: &Path) -> Result<()> {
        self.db.exec(
            "INSERT INTO assets VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET pack = excluded.pack, path = excluded.path, info = excluded.info",
            params![a.id, a.pack, path.to_string_lossy(), serde_json::to_string(a)?, now()],
        )
    }
    /// The checksum is part of the name, so an update never changes a file that a project uses.
    fn place(&self, a: &Asset) -> PathBuf {
        let ext = a.file.rsplit_once('.').map_or("bin", |x| x.1);
        self.dir.join("assets").join(format!("{}-{}.{ext}", a.id, a.sha256[..8].to_ascii_lowercase()))
    }

    /// A temporary file to listen to before downloading. Small, checked, and removed with the cache.
    pub fn preview(&self, id: &str, cache: &Path, h: &Handle) -> Result<PathBuf> {
        if let Some((_, p)) = self.installed()?.into_iter().find(|(a, p)| a.id == id && p.is_file()) {
            return Ok(p);
        }
        let (url, c) = self.remote()?;
        let a = c.assets.iter().find(|a| a.id == id).ok_or_else(|| Error::NotFound(id.into()))?;
        let to = cache.join("previews").join(self.place(a).file_name().expect("has a name"));
        if !to.is_file() {
            download::file(&download::join(&url, &a.file)?, &to, a.size, &a.sha256, h)?;
        }
        Ok(to)
    }

    pub fn download(&self, id: &str, h: &Handle) -> Result<PathBuf> {
        let (url, c) = self.remote()?;
        let a = c.assets.iter().find(|a| a.id == id).ok_or_else(|| Error::NotFound(id.into()))?;
        let to = self.place(a);
        if !to.is_file() {
            download::file(&download::join(&url, &a.file)?, &to, a.size, &a.sha256, h)?;
        }
        self.store(a, &to)?;
        Ok(to)
    }

    pub fn download_pack(&self, id: &str, h: &Handle) -> Result<usize> {
        let (url, c) = self.remote()?;
        let p = c.packs.iter().find(|p| p.id == id).ok_or_else(|| Error::NotFound(id.into()))?;
        let tmp = self.dir.join("downloads").join(format!("{}-{}.bakupack", p.id, &p.sha256[..8]));
        download::file(&download::join(&url, &p.file)?, &tmp, p.size, &p.sha256, h)?;
        h.detail("Installing");
        let r = self.install(&tmp, &h.cancel, &mut |_| {});
        drop(std::fs::remove_file(&tmp));
        r.map(|p| p.assets.len())
    }

    /// Reads a pack without installing it.
    pub fn inspect(path: &Path) -> Result<Pack> {
        Self::open(path).map(|x| x.1)
    }
    fn open(path: &Path) -> Result<(Archive, Pack)> {
        let mut z = Archive::open(path, PACK, &FILES)?;
        let p: Pack = serde_json::from_str(&z.text("pack.json")?)?;
        if p.format != PACK_FORMAT || p.format_version != 1 {
            return invalid("This is not an asset pack that this BakuEdit can read.");
        }
        check_id(&p.id)?;
        if p.name.trim().is_empty() || p.version.trim().is_empty() || p.assets.is_empty() {
            return invalid("The pack needs a name, a version and at least one asset.");
        }
        let mut ids = HashSet::new();
        for a in &p.assets {
            a.check()?;
            if !ids.insert(a.id.as_str()) {
                return invalid(format!("The pack lists {} twice.", a.id));
            }
            if !z.has(&a.file) {
                return invalid(format!("The file of {} is missing in the pack.", a.id));
            }
        }
        Ok((z, p))
    }

    /// Checks every file against its checksum before anything becomes visible.
    pub fn install(&self, path: &Path, cancel: &Cancel, progress: &mut dyn FnMut(f64)) -> Result<Pack> {
        let (mut z, p) = Self::open(path)?;
        let stage = self.dir.join("stage").join(uuid::Uuid::new_v4().to_string());
        let r = (|| -> Result<Vec<(Asset, PathBuf, PathBuf)>> {
            let mut done = vec![];
            for (i, a) in p.assets.iter().enumerate() {
                cancel.check()?;
                let tmp = stage.join(format!("{i}"));
                z.extract(&a.file, &tmp)?;
                if !sha256_file(&tmp, cancel)?.eq_ignore_ascii_case(&a.sha256) {
                    return invalid(format!("The file of {} is damaged: its checksum does not match.", a.id));
                }
                check_content(a, &tmp)?;
                let mut a = a.clone();
                a.pack = p.id.clone();
                let to = self.place(&a);
                done.push((a, tmp, to));
                progress((i + 1) as f64 / p.assets.len() as f64);
            }
            Ok(done)
        })();
        let r = r.and_then(|files| {
            std::fs::create_dir_all(self.dir.join("assets"))?;
            for (_, tmp, to) in &files {
                std::fs::rename(tmp, to)?;
            }
            let info = Pack { asset_ids: p.assets.iter().map(|a| a.id.clone()).collect(), assets: vec![], ..p.clone() };
            self.db.all(|t| {
                for (a, _, to) in &files {
                    t.execute(
                        "INSERT INTO assets VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET pack = excluded.pack, path = excluded.path, info = excluded.info",
                        params![a.id, a.pack, to.to_string_lossy(), serde_json::to_string(a)?, now()],
                    )?;
                }
                t.execute("INSERT INTO packs VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO UPDATE SET version = excluded.version, info = excluded.info", params![p.id, p.version, serde_json::to_string(&info)?, now()])?;
                Ok(())
            })
        });
        drop(std::fs::remove_dir_all(&stage));
        r.map(|_| p)
    }

    /// Projects from the recent list that use these assets
    pub fn users(&self, ids: &HashSet<String>) -> Result<Vec<(String, Vec<String>)>> {
        let mut out = vec![];
        for path in self.db.rows("SELECT path FROM recent", [], |r| r.get::<_, String>(0))? {
            let Ok(s) = std::fs::read_to_string(&path) else { continue };
            let Ok(p) = Project::parse(&s) else { continue };
            let hit: Vec<String> =
                p.media.iter().filter_map(|m| m.asset.as_ref()).filter(|a| ids.contains(&a.id)).map(|a| a.id.clone()).collect();
            if !hit.is_empty() {
                out.push((path, hit));
            }
        }
        Ok(out)
    }

    /// Deletes a pack or a single asset. Files that known projects use are only deleted with `force`.
    pub fn remove(&self, pack: Option<&str>, asset: Option<&str>, force: bool) -> Result<Vec<(String, Vec<String>)>> {
        let mine: Vec<(Asset, PathBuf)> =
            self.installed()?.into_iter().filter(|(a, _)| Some(a.pack.as_str()) == pack || Some(a.id.as_str()) == asset).collect();
        let users = self.users(&mine.iter().map(|(a, _)| a.id.clone()).collect())?;
        if !users.is_empty() && !force {
            return Ok(users);
        }
        for (a, p) in &mine {
            if p.is_file() {
                std::fs::remove_file(p)?;
            }
            self.db.exec("DELETE FROM assets WHERE id = ?1", [&a.id])?;
        }
        if let Some(p) = pack {
            self.db.exec("DELETE FROM packs WHERE id = ?1", [p])?;
        }
        Ok(vec![])
    }
}

/// Compares versions such as 1.10.0 number by number.
pub fn newer(a: &str, b: &str) -> bool {
    let n = |s: &str| -> Vec<u64> {
        s.split('.').map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect()
    };
    n(a) > n(b)
}

/// Writes a pack from local files. `files` belongs to `pack.assets`, one by one.
pub fn build_pack(mut pack: Pack, files: &[PathBuf], to: &Path, cancel: &Cancel) -> Result<Pack> {
    pack.format = PACK_FORMAT.into();
    pack.format_version = 1;
    pack.asset_ids.clear();
    (pack.file, pack.sha256, pack.size) = (String::new(), String::new(), 0);
    if pack.assets.len() != files.len() {
        return invalid("Every asset needs a file.");
    }
    for (a, f) in pack.assets.iter_mut().zip(files) {
        a.size = std::fs::metadata(f)?.len();
        a.sha256 = sha256_file(f, cancel)?;
        a.pack = pack.id.clone();
        a.check()?;
        check_content(a, f)?;
    }
    check_id(&pack.id)?;
    let mut w = Writer::create(to)?;
    w.text("pack.json", &serde_json::to_string_pretty(&pack)?)?;
    let licenses: String = pack
        .assets
        .iter()
        .map(|a| {
            format!(
                "{} ({})\n  Author: {}\n  License: {} {}\n  Source: {}\n{}\n",
                a.name,
                a.file,
                a.author,
                a.license.id,
                a.license.url,
                a.source,
                if a.license.attribution.is_empty() { String::new() } else { format!("  Attribution: {}\n", a.license.attribution) }
            )
        })
        .collect();
    w.text("LICENSES.txt", &licenses)?;
    for (a, f) in pack.assets.iter().zip(files) {
        w.file(&a.file, f, cancel)?;
    }
    w.finish()?;
    Ok(pack)
}

/// Credits for everything from the library that a project uses
pub fn attribution(p: &Project) -> String {
    let mut by: BTreeMap<&str, Vec<&crate::model::Media>> = BTreeMap::new();
    let used: HashSet<&str> =
        p.sequences.iter().flat_map(|q| &q.tracks).flat_map(|t| &t.clips).filter_map(|c| c.media.as_deref()).collect();
    for m in p.media.iter().filter(|m| m.asset.is_some() && used.contains(m.id.as_str())) {
        by.entry(&m.asset.as_ref().expect("filtered").license).or_default().push(m);
    }
    let mut s = format!("Credits for “{}”\n\n", p.name);
    if by.is_empty() {
        s.push_str("This project uses no assets from the library.\n");
    }
    for (license, list) in by {
        s.push_str(&format!("{license}\n"));
        for m in list {
            let a = m.asset.as_ref().expect("filtered");
            s.push_str(&format!("  {} by {}\n", m.name, a.author));
            if !a.attribution.is_empty() {
                s.push_str(&format!("    Required: {}\n", a.attribution));
            }
        }
        s.push('\n');
    }
    s.push_str("Files that you imported yourself are not listed. Their terms are up to you.\nA license describes permission from the author. It does not guarantee that automatic systems will never report a match.\n");
    s
}
