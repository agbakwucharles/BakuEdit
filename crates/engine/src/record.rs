//! Records the screen, a camera or the microphone into files that are then imported like any other.
//!
//! macOS asks for permission the first time. On Linux, FFmpeg can only record X11 screens: Wayland does not let
//! programs read the screen without its portal, which is not supported yet.

use crate::{
    audio::output::Recorder,
    error::{Error, Result},
    ffmpeg::{self, Guard, Messages},
};
use parking_lot::Mutex;
use serde::Serialize;
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Sources {
    pub screens: Vec<Source>,
    pub cameras: Vec<Source>,
    /// Why something is not available here
    pub notes: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub id: String,
    pub name: String,
}

pub fn sources() -> Result<Sources> {
    let mut s = Sources::default();
    let list = |args: &[&str]| -> Result<String> {
        let mut c = ffmpeg::command(&ffmpeg::ffmpeg()?);
        c.args(["-hide_banner", "-nostdin"]).args(args).stdin(Stdio::null());
        // Listing devices always ends with an error, so only the text counts.
        let o = c.output()?;
        Ok(format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    if cfg!(target_os = "macos") {
        let t = list(&["-f", "avfoundation", "-list_devices", "true", "-i", ""])?;
        for l in t.lines().take_while(|l| !l.contains("audio devices")) {
            let Some((id, name)) = l.rsplit_once("] [").or_else(|| l.split_once(" [")).and_then(|x| x.1.split_once("] ")) else { continue };
            if id.parse::<u32>().is_err() {
                continue;
            }
            let e = Source { id: id.into(), name: name.trim().into() };
            if name.contains("Capture screen") { s.screens.push(e) } else { s.cameras.push(e) }
        }
        if s.screens.is_empty() {
            s.notes.push("This FFmpeg offers no screen to record. It may lack avfoundation, or macOS has not granted the permission “Screen Recording”.".into());
        }
    } else if cfg!(windows) {
        s.screens.push(Source { id: "desktop".into(), name: "Whole desktop".into() });
        for l in list(&["-f", "dshow", "-list_devices", "true", "-i", "dummy"])?.lines().filter(|l| l.contains("(video)")) {
            if let Some(n) = l.split('"').nth(1) {
                s.cameras.push(Source { id: n.into(), name: n.into() });
            }
        }
    } else {
        match (std::env::var("DISPLAY"), std::env::var("XDG_SESSION_TYPE").as_deref()) {
            (_, Ok("wayland")) | (Err(_), _) => s.notes.push("Screen recording needs an X11 session. Wayland is not supported yet.".into()),
            (Ok(d), _) => s.screens.push(Source { id: d.clone(), name: format!("X11 display {d}") }),
        }
        for e in std::fs::read_dir("/dev").into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("video") {
                let name = std::fs::read_to_string(format!("/sys/class/video4linux/{n}/name")).unwrap_or_else(|_| n.clone());
                s.cameras.push(Source { id: format!("/dev/{n}"), name: name.trim().into() });
            }
        }
    }
    Ok(s)
}

struct Session {
    child: Option<(Guard, Messages, PathBuf)>,
    microphone: Option<Recorder>,
    started: Instant,
}
#[derive(Default)]
pub struct Recording(Mutex<Option<Session>>);

#[derive(Clone, Debug, Default, Serialize)]
pub struct RecordState {
    pub active: bool,
    pub seconds: f64,
    pub level: f32,
    pub error: Option<String>,
}

fn capture(kind: &str, id: &str, fps: u32, to: &Path) -> Result<Command> {
    let caps = ffmpeg::capabilities()?;
    let mut c = ffmpeg::command(&ffmpeg::ffmpeg()?);
    c.args(["-hide_banner", "-v", "error"]);
    let rate = fps.clamp(5, 60).to_string();
    if cfg!(target_os = "macos") {
        if id.parse::<u32>().is_err() {
            return Err(Error::Invalid("The recording source is not valid.".into()));
        }
        c.args(["-f", "avfoundation"]);
        if kind == "screen" {
            c.args(["-capture_cursor", "1"]);
        }
        c.args(["-framerate", &rate, "-pixel_format", "uyvy422", "-i", &format!("{id}:none")]);
    } else if cfg!(windows) {
        if kind == "screen" {
            c.args(["-f", "gdigrab", "-framerate", &rate, "-i", "desktop"]);
        } else {
            if id.contains(['"', ':']) {
                return Err(Error::Invalid("The name of the camera is not supported.".into()));
            }
            c.args(["-f", "dshow", "-i", &format!("video={id}")]);
        }
    } else if kind == "screen" {
        c.args(["-f", "x11grab", "-framerate", &rate, "-i", id]);
    } else {
        if !id.starts_with("/dev/video") {
            return Err(Error::Invalid("The recording source is not valid.".into()));
        }
        c.args(["-f", "v4l2", "-framerate", &rate, "-i", id]);
    }
    c.args(["-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p"]);
    if caps.encoders.contains("libx264") {
        c.args(["-c:v", "libx264", "-preset", "ultrafast", "-crf", "18"]);
    } else {
        c.args(["-c:v", "mpeg4", "-q:v", "3"]);
    }
    // Matroska stays readable if the recording ends abruptly.
    c.args(["-r", &rate, "-f", "matroska", "-y"]).arg(ffmpeg::url(to));
    Ok(c)
}

impl Recording {
    /// `kind` is screen, camera or empty for sound only.
    pub fn start(&self, kind: &str, id: &str, fps: u32, microphone: Option<&str>, dir: &Path) -> Result<()> {
        let mut g = self.0.lock();
        if g.is_some() {
            return Err(Error::Invalid("A recording is already running.".into()));
        }
        std::fs::create_dir_all(dir)?;
        let name = format!("Recording {}", crate::db::now());
        let mut child = None;
        if !kind.is_empty() {
            let to = dir.join(format!("{name}.mkv"));
            let mut c = capture(kind, id, fps, &to)?;
            c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
            let mut p = Guard(c.spawn()?);
            let mut m = Messages::collect(&mut p.0);
            std::thread::sleep(std::time::Duration::from_millis(700));
            if p.0.try_wait()?.is_some() {
                return Err(Error::Unavailable(format!(
                    "The recording did not start. The system may not allow it: {}",
                    ffmpeg::explain(&m.text())
                )));
            }
            child = Some((p, m, to));
        }
        let microphone = microphone.map(|d| Recorder::start(d, &dir.join(format!("{name}.wav")))).transpose()?;
        if child.is_none() && microphone.is_none() {
            return Err(Error::Invalid("Choose something to record.".into()));
        }
        *g = Some(Session { child, microphone, started: Instant::now() });
        Ok(())
    }

    pub fn state(&self) -> RecordState {
        let mut g = self.0.lock();
        let Some(s) = g.as_mut() else { return RecordState::default() };
        let gone = s.child.as_mut().is_some_and(|c| !matches!(c.0.0.try_wait(), Ok(None)));
        RecordState {
            active: true,
            seconds: s.started.elapsed().as_secs_f64(),
            level: s.microphone.as_ref().map_or(0.0, |m| f32::from_bits(m.level.load(std::sync::atomic::Ordering::Relaxed) as u32)),
            error: gone.then(|| "The recording ended early.".into()),
        }
    }

    pub fn stop(&self) -> Result<Vec<PathBuf>> {
        let Some(s) = self.0.lock().take() else { return Ok(vec![]) };
        let mut out = vec![];
        let mut trouble = None;
        if let Some((mut p, mut m, path)) = s.child {
            // FFmpeg finishes the file when it reads a q.
            if let Some(mut i) = p.0.stdin.take() {
                drop(i.write_all(b"q\n"));
            }
            let end = Instant::now() + std::time::Duration::from_secs(15);
            while matches!(p.0.try_wait(), Ok(None)) && Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            drop(p);
            if std::fs::metadata(&path).is_ok_and(|x| x.len() > 1000) { out.push(path) } else { trouble = Some(ffmpeg::explain(&m.text())) }
        }
        if let Some(r) = s.microphone {
            out.push(r.stop()?);
        }
        match trouble {
            Some(t) if out.is_empty() => Err(Error::Unavailable(format!("Nothing was recorded: {t}"))),
            _ => Ok(out),
        }
    }
}
