//! Downloads that resume, retry and check what they received

use crate::{
    error::{Error, Result, invalid},
    jobs::{Cancel, Handle},
};
use std::{
    io::{Read, Write},
    path::Path,
    time::Duration,
};

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .user_agent("BakuEdit")
        .http_status_as_error(false)
        .build()
        .into()
}

/// Encrypted addresses only, except on this computer
pub fn check_url(u: &str) -> Result<()> {
    let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
        .iter()
        .any(|p| u.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with([':', '/'])));
    if (u.starts_with("https://") || local) && !u.contains(char::is_whitespace) && !u.contains('@') {
        Ok(())
    } else {
        invalid("The address must begin with https://.")
    }
}

/// The address of a file beside the catalog
pub fn join(catalog: &str, file: &str) -> Result<String> {
    crate::zipsafe::safe_name(file)?;
    let base = catalog.split(['?', '#']).next().unwrap_or(catalog).rsplit_once('/').map_or(catalog, |x| x.0);
    let path: Vec<String> = file
        .split('/')
        .map(|p| {
            p.bytes()
                .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
                .collect()
        })
        .collect();
    Ok(format!("{base}/{}", path.join("/")))
}

fn net(e: impl std::fmt::Display) -> Error {
    Error::Network(e.to_string())
}

pub fn text(url: &str, limit: u64, cancel: &Cancel) -> Result<String> {
    check_url(url)?;
    cancel.check()?;
    let r = agent().get(url).call().map_err(net)?;
    if !r.status().is_success() {
        return Err(Error::Network(format!("The server answered with status {}.", r.status().as_u16())));
    }
    let mut b = vec![];
    r.into_body().into_reader().take(limit + 1).read_to_end(&mut b).map_err(net)?;
    if b.len() as u64 > limit {
        return invalid("The answer of the server is too large.");
    }
    String::from_utf8(b).map_err(|_| Error::Network("The answer of the server is not text.".into()))
}

/// Downloads to a `.part` file, which a later call continues, and moves it into place after the checksum matched.
pub fn file(url: &str, to: &Path, size: u64, sha256: &str, h: &Handle) -> Result<()> {
    check_url(url)?;
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d)?;
    }
    let part = to.with_extension("part");
    let mut last = Error::Network("The download did not start.".into());
    for attempt in 0..4 {
        if attempt > 0 {
            h.detail(format!("Trying again ({attempt} of 3)"));
            for _ in 0..(5 << attempt) {
                h.cancel.check()?;
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        match get(url, &part, size, h) {
            Ok(()) => {
                let sum = super::sha256_file(&part, &h.cancel)?;
                if sum.eq_ignore_ascii_case(sha256) {
                    std::fs::rename(&part, to)?;
                    return Ok(());
                }
                drop(std::fs::remove_file(&part));
                last = Error::Network("The download is damaged: its checksum does not match.".into());
                // Twice the same answer: the server has a different file.
                if attempt > 0 {
                    break;
                }
            }
            // The part stays, so that the download can go on later.
            Err(e @ (Error::Cancelled | Error::NotFound(_))) => return Err(e),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn get(url: &str, part: &Path, size: u64, h: &Handle) -> Result<()> {
    let mut have = std::fs::metadata(part).map_or(0, |m| m.len());
    if have == size {
        return Ok(());
    }
    if have > size {
        std::fs::remove_file(part)?;
        have = 0;
    }
    let mut q = agent().get(url);
    if have > 0 {
        q = q.header("Range", &format!("bytes={have}-"));
    }
    let r = q.call().map_err(net)?;
    let append = match r.status().as_u16() {
        206 => r.headers().get("content-range").and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with(&format!("bytes {have}-"))),
        200 => false,
        s @ (401 | 403 | 404 | 410) => return Err(Error::NotFound(format!("The file on the server (status {s})"))),
        s => return Err(Error::Network(format!("The server answered with status {s}."))),
    };
    if r.status().as_u16() == 206 && !append {
        std::fs::remove_file(part)?;
        return Err(Error::Network("The server continued at the wrong place.".into()));
    }
    let mut f = std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(part)?;
    let mut at = if append { have } else { 0 };
    let mut body = r.into_body().into_reader();
    let mut b = vec![0; 1 << 16];
    loop {
        h.cancel.check()?;
        let n = body.read(&mut b).map_err(net)?;
        if n == 0 {
            break;
        }
        at += n as u64;
        if at > size {
            return Err(Error::Network("The server sent more than expected.".into()));
        }
        f.write_all(&b[..n])?;
        h.progress(at as f64 / size as f64, format!("{:.1} of {:.1} MB", at as f64 / 1e6, size as f64 / 1e6));
    }
    f.sync_all()?;
    if at == size { Ok(()) } else { Err(Error::Network("The connection ended early.".into())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert!(check_url("https://example.com/a.json").is_ok() && check_url("http://127.0.0.1:80/a").is_ok());
        for u in ["http://example.com/a", "file:///etc/passwd", "http://localhost.evil.com/", "https://a@b.com/", "ftp://x"] {
            assert!(check_url(u).is_err(), "{u}");
        }
        assert_eq!(join("https://x.org/a/catalog.json?z=1", "b c/d.ogg").unwrap(), "https://x.org/a/b%20c/d.ogg");
        assert!(join("https://x.org/catalog.json", "../secret").is_err());
    }
}
