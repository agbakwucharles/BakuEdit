//! Speech to captions with whisper.cpp, which runs as a separate program like FFmpeg

use crate::{
    captions::Cue,
    error::{Error, Result},
    ffmpeg,
    jobs::Handle,
    model::Media,
    time::{Ticks, from_seconds, seconds},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::Stdio,
};

/// Looks for `whisper-cli` in the chosen folder, beside the app, on PATH and in the usual places.
pub fn engine(custom: Option<&Path>) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec![];
    if let Some(c) = custom.filter(|c| !c.as_os_str().is_empty()) {
        if c.is_file() {
            return Some(c.into());
        }
        dirs.push(c.into());
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        dirs.push(d);
    }
    dirs.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    dirs.iter().map(|d| d.join(format!("whisper-cli{}", std::env::consts::EXE_SUFFIX))).find(|p| p.is_file())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Request {
    pub model: String,
    /// ISO code, or "auto"
    pub language: String,
    pub translate: bool,
    /// Longest caption in characters
    pub width: usize,
    pub threads: usize,
}
impl Default for Request {
    fn default() -> Self {
        Request { model: "whisper-base".into(), language: "auto".into(), translate: false, width: 42, threads: 4 }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Transcript {
    pub language: String,
    /// Times are positions in the source
    pub cues: Vec<Cue>,
}

pub fn transcribe(program: &Path, model: &Path, m: &Media, from: Ticks, to: Ticks, r: &Request, h: &Handle) -> Result<Transcript> {
    if !m.has_audio {
        return Err(Error::Invalid(format!("{} has no sound.", m.name)));
    }
    if r.language.len() > 12 || !r.language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err(Error::Invalid("The language is not valid.".into()));
    }
    let work = tempfile::tempdir()?;
    let wav = work.path().join("speech.wav");
    h.detail("Preparing the sound");
    let mut c = ffmpeg::base()?;
    c.args(["-ss", &format!("{:.4}", seconds(from)), "-t", &format!("{:.4}", seconds(to - from))]);
    ffmpeg::guard(&mut c)
        .arg("-i")
        .arg(ffmpeg::url(Path::new(&m.path)))
        .args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", "-y"])
        .arg(ffmpeg::url(&wav));
    ffmpeg::run(c, &h.cancel, |_| {})?;
    let out = work.path().join("result");
    let mut c = ffmpeg::command(program);
    c.arg("-m").arg(model).arg("-f").arg(&wav).arg("-of").arg(&out);
    c.args(["-ojf", "-pp", "-l", &r.language, "-t", &r.threads.clamp(1, 32).to_string()]);
    if r.translate {
        c.arg("-tr");
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = ffmpeg::Guard(c.spawn().map_err(|e| Error::Unavailable(format!("whisper.cpp could not be started: {e}")))?);
    let (tx, rx) = std::sync::mpsc::channel();
    let e = child.0.stderr.take().expect("piped");
    std::thread::spawn(move || {
        BufReader::new(e).split(b'\n').map_while(|l| l.ok()).try_for_each(|l| tx.send(String::from_utf8_lossy(&l).into_owned()))
    });
    let mut tail: Vec<String> = vec![];
    loop {
        h.cancel.check()?;
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(l) => {
                if let Some(p) = l.split("progress =").nth(1).and_then(|p| p.trim().trim_end_matches('%').parse::<f64>().ok()) {
                    h.progress(p / 100.0, "Listening");
                }
                tail.push(l);
                if tail.len() > 5 {
                    tail.remove(0);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    if !child.0.wait()?.success() {
        return Err(Error::Invalid(format!("whisper.cpp stopped: {}", tail.join(" "))));
    }
    // Words that were cut between two tokens may contain broken characters.
    let v: Value = serde_json::from_str(&String::from_utf8_lossy(&std::fs::read(out.with_extension("json"))?))?;
    Ok(Transcript { language: v["result"]["language"].as_str().unwrap_or("").into(), cues: cues(&v, r.width.clamp(10, 200), from) })
}

/// Joins tokens to words and words to captions of a readable length.
fn cues(v: &Value, width: usize, offset: Ticks) -> Vec<Cue> {
    let mut words: Vec<(Ticks, Ticks, String, bool)> = vec![];
    let ms = |x: &Value| x.as_f64().map(|n| from_seconds(n / 1000.0));
    for s in v["transcription"].as_array().into_iter().flatten() {
        let mut fresh = true;
        for t in s["tokens"].as_array().into_iter().flatten() {
            let text = t["text"].as_str().unwrap_or("");
            if text.starts_with("[_") || text.starts_with("<|") || text.is_empty() {
                continue;
            }
            let (Some(a), Some(b)) = (ms(&t["offsets"]["from"]), ms(&t["offsets"]["to"])) else { continue };
            if text.starts_with(' ') || words.is_empty() || fresh {
                words.push((a, b, text.trim().into(), fresh));
            } else if let Some(w) = words.last_mut() {
                w.1 = b;
                w.2.push_str(text.trim_end());
            }
            fresh = false;
        }
    }
    words.retain(|w| !w.2.is_empty() && w.2 != "\u{fffd}");
    let mut out: Vec<Cue> = vec![];
    let mut len = 0;
    let mut closed = true;
    for (a, b, w, fresh) in words {
        let n = w.chars().count();
        let gap = out.last().is_some_and(|c| a + offset - c.end > from_seconds(0.8));
        if closed || gap || len + 1 + n > width || (fresh && len > width / 2) {
            let start = (a + offset).max(out.last().map_or(0, |c: &Cue| c.end));
            out.push(Cue { start, end: (b + offset).max(start + 1), text: w.clone(), words: vec![0] });
            len = n;
        } else {
            let c = out.last_mut().expect("open");
            c.words.push((a + offset - c.start).max(0));
            c.end = c.end.max(b + offset);
            c.text.push(' ');
            c.text.push_str(&w);
            len += n + 1;
        }
        closed = w.ends_with(['.', '!', '?', '。', '！', '？']);
    }
    // Too short to read otherwise
    for i in 0..out.len() {
        let next = out.get(i + 1).map_or(i64::MAX, |c| c.start);
        let c = &mut out[i];
        c.end = c.end.max(c.start + from_seconds(0.5)).min(next).max(c.start + 1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tokens_become_readable_captions() {
        let t = |s: &str, a: i64, b: i64| json!({ "text": s, "offsets": { "from": a, "to": b } });
        let v = json!({ "transcription": [
            { "tokens": [t("[_BEG_]", 0, 0), t(" Hel", 0, 200), t("lo", 200, 400), t(" world", 400, 900), t(".", 900, 950)] },
            { "tokens": [t(" Next", 1000, 1300), t(" one", 1300, 1500), t(" far", 9000, 9100)] },
        ]});
        let c = cues(&v, 42, 0);
        assert_eq!(c.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Hello world.", "Next one", "far"]);
        assert_eq!(c[0].words, [0, from_seconds(0.4)]);
        assert!(c.windows(2).all(|w| w[0].end <= w[1].start));
        assert!(cues(&v, 10, 0).iter().all(|c| c.text.len() <= 12));
    }
}
