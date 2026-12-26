//! Subtitle files

use crate::{
    error::{Result, invalid},
    model::{ClipKind, Sequence, TrackKind},
    time::{Ticks, from_seconds, seconds},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cue {
    pub start: Ticks,
    pub end: Ticks,
    pub text: String,
    /// Start of each word, counted from the start of the cue
    pub words: Vec<Ticks>,
}

fn stamp(t: Ticks, sep: char) -> String {
    let ms = (seconds(t.max(0)) * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02}{sep}{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}
pub fn to_srt(c: &[Cue]) -> String {
    c.iter()
        .enumerate()
        .map(|(i, c)| format!("{}\n{} --> {}\n{}\n\n", i + 1, stamp(c.start, ','), stamp(c.end, ','), c.text.trim()))
        .collect()
}
pub fn to_vtt(c: &[Cue]) -> String {
    let body: String = c
        .iter()
        .map(|c| {
            format!(
                "{} --> {}\n{}\n\n",
                stamp(c.start, '.'),
                stamp(c.end, '.'),
                c.text.trim().replace("-->", "→").replace('&', "&amp;").replace('<', "&lt;")
            )
        })
        .collect();
    format!("WEBVTT\n\n{body}")
}

fn time(s: &str) -> Option<Ticks> {
    let s = s.trim().replace(',', ".");
    let mut v = 0.0;
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    for p in parts {
        v = v * 60.0 + p.parse::<f64>().ok().filter(|x| *x >= 0.0)?;
    }
    Some(from_seconds(v))
}

/// Reads SRT and WebVTT. Styling tags are removed.
pub fn parse(s: &str) -> Result<Vec<Cue>> {
    let s = s.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<Cue> = vec![];
    for block in s.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some((a, b)) = lines.next().and_then(|l| l.split_once("-->")) else { continue };
        let (Some(start), Some(end)) = (time(a), b.split_whitespace().next().and_then(time)) else { continue };
        let mut text = String::new();
        let mut tag = false;
        for ch in lines.collect::<Vec<_>>().join("\n").chars() {
            match ch {
                '<' => tag = true,
                '>' if tag => tag = false,
                _ if !tag => text.push(ch),
                _ => {}
            }
        }
        let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&").trim().to_string();
        if end > start && !text.is_empty() {
            out.push(Cue { start, end, text, words: vec![] });
        }
    }
    if out.is_empty() {
        return invalid("The file contains no subtitles in SRT or WebVTT format.");
    }
    out.sort_by_key(|c| c.start);
    // Cues that overlap cannot share a track, so the earlier one ends first.
    for i in 1..out.len() {
        let next = out[i].start;
        let c = &mut out[i - 1];
        c.end = c.end.min(next);
    }
    out.retain(|c| c.end > c.start);
    Ok(out)
}

/// Captions of a sequence, counted from `from`
pub fn from_sequence(q: &Sequence, from: Ticks, to: Ticks) -> Vec<Cue> {
    let mut out: Vec<Cue> = q
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Caption && !t.hidden)
        .flat_map(|t| &t.clips)
        .filter(|c| c.kind == ClipKind::Caption && !c.disabled && c.end() > from && c.start < to)
        .filter_map(|c| {
            Some(Cue {
                start: c.start.max(from) - from,
                end: c.end().min(to) - from,
                text: c.text.as_ref()?.content.clone(),
                words: c.text.as_ref()?.words.clone(),
            })
        })
        .collect();
    out.sort_by_key(|c| c.start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let c = vec![
            Cue { start: from_seconds(1.5), end: from_seconds(3.25), text: "Hello <there> & you".into(), words: vec![] },
            Cue { start: from_seconds(3661.0), end: from_seconds(3662.001), text: "Two\nlines".into(), words: vec![] },
        ];
        assert!(to_srt(&c).contains("01:01:01,000 --> 01:01:02,001"));
        assert_eq!(parse(&to_vtt(&c)).unwrap(), c);
        assert_eq!(parse(&to_srt(&c[1..])).unwrap(), c[1..]);
    }

    #[test]
    fn untidy_files() {
        let s = "\u{feff}1\r\n00:00:01,000 --> 00:00:04,000 X1:3\r\n<i>One</i>\r\n\r\n2\r\n00:00:03,000 --> 00:00:05,000\r\nTwo\r\n\r\nbroken\r\n";
        let c = parse(s).unwrap();
        assert_eq!((c.len(), c[0].text.as_str(), c[0].end), (2, "One", from_seconds(3.0)));
        assert!(parse("nothing here").is_err());
    }
}
