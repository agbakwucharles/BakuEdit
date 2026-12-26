//! Local settings and indexes in SQLite. Projects and media are never stored here.

use crate::error::Result;
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::path::Path;

pub struct Db(Mutex<Connection>);

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS recent (path TEXT PRIMARY KEY, id TEXT NOT NULL, name TEXT NOT NULL, opened INTEGER NOT NULL, info TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS favorites (kind TEXT NOT NULL, id TEXT NOT NULL, PRIMARY KEY (kind, id));
CREATE TABLE IF NOT EXISTS used (kind TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (kind, id));
CREATE TABLE IF NOT EXISTS assets (id TEXT PRIMARY KEY, pack TEXT NOT NULL, path TEXT NOT NULL, info TEXT NOT NULL, added INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS assets_pack ON assets (pack);
CREATE TABLE IF NOT EXISTS packs (id TEXT PRIMARY KEY, version TEXT NOT NULL, info TEXT NOT NULL, added INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS catalogs (url TEXT PRIMARY KEY, fetched INTEGER NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS templates (id TEXT PRIMARY KEY, path TEXT NOT NULL, info TEXT NOT NULL, added INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS presets (id TEXT PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL, body TEXT NOT NULL, added INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS exports (id INTEGER PRIMARY KEY, project TEXT NOT NULL, path TEXT NOT NULL, at INTEGER NOT NULL, info TEXT NOT NULL);
";

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

impl Db {
    pub fn open(p: &Path) -> Result<Db> {
        let c = Connection::open(p)?;
        c.pragma_update(None, "journal_mode", "WAL")?;
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 1 {
            return crate::error::invalid("The local data comes from a newer version of BakuEdit.");
        }
        c.execute_batch(SCHEMA)?;
        c.pragma_update(None, "user_version", 1)?;
        Ok(Db(Mutex::new(c)))
    }
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let s: Option<String> = self.0.lock().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()))
    }
    pub fn set(&self, key: &str, v: &impl Serialize) -> Result<()> {
        self.exec(
            "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, serde_json::to_string(v)?],
        )
    }
    pub fn exec(&self, sql: &str, p: impl rusqlite::Params) -> Result<()> {
        self.0.lock().execute(sql, p)?;
        Ok(())
    }
    pub fn rows<T>(&self, sql: &str, p: impl rusqlite::Params, f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let c = self.0.lock();
        let mut s = c.prepare(sql)?;
        let r = s.query_map(p, f)?.collect::<rusqlite::Result<Vec<T>>>()?;
        Ok(r)
    }
    /// Several changes that happen together or not at all
    pub fn all<T>(&self, f: impl FnOnce(&rusqlite::Transaction) -> Result<T>) -> Result<T> {
        let mut c = self.0.lock();
        let t = c.transaction()?;
        let r = f(&t)?;
        t.commit()?;
        Ok(r)
    }

    pub fn favorites(&self) -> Result<Vec<(String, String)>> {
        self.rows("SELECT kind, id FROM favorites", [], |r| Ok((r.get(0)?, r.get(1)?)))
    }
    pub fn favorite(&self, kind: &str, id: &str, on: bool) -> Result<()> {
        self.exec(
            if on { "INSERT OR IGNORE INTO favorites VALUES (?1, ?2)" } else { "DELETE FROM favorites WHERE kind = ?1 AND id = ?2" },
            [kind, id],
        )
    }
    pub fn touch(&self, kind: &str, id: &str) -> Result<()> {
        self.exec("INSERT INTO used VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET at = excluded.at", params![kind, id, now()])
    }
    pub fn recently_used(&self, kind: &str) -> Result<Vec<String>> {
        self.rows("SELECT id FROM used WHERE kind = ?1 ORDER BY at DESC LIMIT 50", [kind], |r| r.get(0))
    }
    pub fn opened(&self, path: &str, id: &str, name: &str, info: &Value) -> Result<()> {
        self.exec("INSERT INTO recent VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO UPDATE SET id = excluded.id, name = excluded.name, opened = excluded.opened, info = excluded.info", params![path, id, name, now(), info.to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_values_across_openings() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.db");
        {
            let db = Db::open(&p).unwrap();
            db.set("a", &vec![1, 2]).unwrap();
            db.set("a", &vec![3]).unwrap();
            db.favorite("music", "x", true).unwrap();
            db.favorite("music", "x", true).unwrap();
            assert!(
                db.all(|t| {
                    t.execute("DELETE FROM settings", [])?;
                    crate::error::invalid::<()>("stop")
                })
                .is_err()
            );
        }
        let db = Db::open(&p).unwrap();
        assert_eq!(db.get::<Vec<i32>>("a").unwrap(), Some(vec![3]));
        assert_eq!(db.get::<i32>("missing").unwrap(), None);
        assert_eq!(db.favorites().unwrap().len(), 1);
        db.favorite("music", "x", false).unwrap();
        assert!(db.favorites().unwrap().is_empty());
        db.exec("PRAGMA user_version = 99", []).unwrap();
        drop(db);
        assert!(Db::open(&p).is_err());
    }
}
