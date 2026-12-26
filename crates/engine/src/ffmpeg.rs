//! Finds and runs FFmpeg.
//!
//! Imported files are untrusted. FFmpeg runs as a separate process, arguments never pass through a shell, inputs may
//! only be local files, and only demuxers of the supported formats are allowed. A playlist cannot open a URL.

use crate::{
    error::{Error, Result},
    jobs::Cancel,
};
use parking_lot::RwLock;
use serde::Serialize;
use std::{
    collections::{BTreeSet, HashMap},
    ffi::OsString,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::LazyLock,
};

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tools {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub version: String,
    pub license: String,
}

static TOOLS: LazyLock<RwLock<Tools>> = LazyLock::new(|| RwLock::new(find(None)));
static CAPS: LazyLock<RwLock<HashMap<PathBuf, Capabilities>>> = LazyLock::new(Default::default);

pub const FORMATS: &str = "mov,matroska,webm,avi,mpeg,mpegts,mpegvideo,mp3,wav,w64,aac,flac,ogg,gif,apng,image2,png_pipe,jpeg_pipe,webp_pipe,webp,webp_anim,bmp_pipe,tiff_pipe,f32le,rawvideo,srt,webvtt,ffmetadata,lavfi,aiff,caf,concat";

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Looks in the folder chosen by the user, beside the app, on PATH and in the usual places.
/// Desktop apps on macOS do not inherit the PATH of the terminal.
pub fn find(custom: Option<&Path>) -> Tools {
    let mut dirs: Vec<PathBuf> = vec![];
    if let Some(c) = custom.filter(|c| !c.as_os_str().is_empty()) {
        dirs.push(if c.is_file() { c.parent().unwrap_or(c).into() } else { c.into() });
    }
    if let Some(v) = std::env::var_os("BAKUEDIT_FFMPEG_DIR") {
        dirs.push(v.into());
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        dirs.push(d.join("ffmpeg"));
        dirs.push(d);
    }
    dirs.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
    if cfg!(windows) {
        for v in ["LOCALAPPDATA", "ProgramFiles", "ProgramData"] {
            if let Some(b) = std::env::var_os(v).map(PathBuf::from) {
                dirs.extend([b.join("Microsoft/WinGet/Links"), b.join("ffmpeg/bin"), b.join("chocolatey/bin")]);
            }
        }
        dirs.push("C:/ffmpeg/bin".into());
    } else {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/opt/local/bin", "/snap/bin"].map(PathBuf::from));
    }
    let locate = |n: &str| dirs.iter().map(|d| d.join(exe(n))).find(|p| p.is_file());
    let mut t = Tools { ffmpeg: locate("ffmpeg"), ffprobe: locate("ffprobe"), ..Default::default() };
    if let Some(f) = &t.ffmpeg
        && let Ok(o) = command(f).arg("-version").output()
    {
        let s = String::from_utf8_lossy(&o.stdout);
        t.version = s.lines().next().and_then(|l| l.split_whitespace().nth(2)).unwrap_or("").into();
        t.license = if s.contains("--enable-nonfree") {
            "nonfree (this build may not be redistributed)"
        } else if s.contains("--enable-gpl") {
            "GPL"
        } else {
            "LGPL"
        }
        .into();
    }
    t
}

pub fn tools() -> Tools {
    TOOLS.read().clone()
}
pub fn set_tools(custom: Option<&Path>) -> Tools {
    let t = find(custom);
    *TOOLS.write() = t.clone();
    t
}

const MISSING: &str = "FFmpeg was not found. Install it, or choose its folder in the settings.";
pub fn ffmpeg() -> Result<PathBuf> {
    TOOLS.read().ffmpeg.clone().ok_or_else(|| Error::Unavailable(MISSING.into()))
}
pub fn ffprobe() -> Result<PathBuf> {
    TOOLS.read().ffprobe.clone().ok_or_else(|| Error::Unavailable(MISSING.replace("FFmpeg was", "FFprobe was")))
}

/// A command that never opens a console window
pub fn command(p: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(p);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// A path that FFmpeg cannot mistake for an option, a protocol or a pattern
pub fn url(p: &Path) -> OsString {
    let mut s = OsString::from("file:");
    s.push(p);
    s
}

/// Input options that keep an untrusted file local
pub fn guard(c: &mut Command) -> &mut Command {
    c.args(["-protocol_whitelist", "file,pipe", "-format_whitelist", FORMATS])
}

pub fn base() -> Result<Command> {
    let mut c = command(&ffmpeg()?);
    c.args(["-hide_banner", "-nostdin", "-v", "error"]);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    Ok(c)
}

/// Collects the end of a child's messages on its own thread, so that a full pipe never blocks it.
pub struct Messages(Option<std::thread::JoinHandle<String>>);
impl Messages {
    pub fn collect(child: &mut Child) -> Messages {
        let e = child.stderr.take();
        Messages(e.map(|e| {
            std::thread::spawn(move || {
                let mut keep: Vec<String> = vec![];
                for l in BufReader::new(e).split(b'\n').map_while(|l| l.ok()) {
                    keep.push(String::from_utf8_lossy(&l).trim().to_string());
                    if keep.len() > 60 {
                        keep.remove(0);
                    }
                }
                keep.join("\n")
            })
        }))
    }
    pub fn text(&mut self) -> String {
        self.0.take().and_then(|h| h.join().ok()).unwrap_or_default()
    }
}

/// Kills the process when it goes out of scope.
pub struct Guard(pub Child);
impl Drop for Guard {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            drop(self.0.kill());
        }
        drop(self.0.wait());
    }
}

/// Runs to the end while watching `cancel`. `progress` receives the position in seconds.
pub fn run(mut c: Command, cancel: &Cancel, mut progress: impl FnMut(f64) + Send) -> Result<String> {
    c.args(["-progress", "pipe:1"]).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    // `-progress` is a global option, so it may follow the output.
    let mut child = Guard(c.spawn()?);
    let mut messages = Messages::collect(&mut child.0);
    let out = child.0.stdout.take().expect("piped");
    let pid_cancel = cancel.clone();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(|l| l.ok()) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    loop {
        if pid_cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(l) => {
                if let Some(us) = l.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
                    progress(us / 1e6);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let ok = child.0.wait()?.success();
    let m = messages.text();
    if ok { Ok(m) } else { Err(Error::Ffmpeg(explain(&m))) }
}

/// Runs a short command and returns its output.
pub fn output(mut c: Command, limit: u64) -> Result<Vec<u8>> {
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = Guard(c.spawn()?);
    let mut messages = Messages::collect(&mut child.0);
    let mut out = vec![];
    child.0.stdout.take().expect("piped").take(limit).read_to_end(&mut out)?;
    if out.len() as u64 >= limit {
        return Err(Error::Ffmpeg("The answer was larger than expected.".into()));
    }
    if child.0.wait()?.success() { Ok(out) } else { Err(Error::Ffmpeg(explain(&messages.text()))) }
}

pub fn explain(m: &str) -> String {
    let m = m.trim();
    if m.is_empty() {
        "The process stopped without a message.".into()
    } else {
        m.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" · ")
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub encoders: BTreeSet<String>,
    pub decoders: BTreeSet<String>,
    pub filters: BTreeSet<String>,
    pub hwaccels: Vec<String>,
    /// Hardware encoders that produced a picture in a test, not just those that FFmpeg was built with
    pub hardware: Vec<String>,
}

pub fn capabilities() -> Result<Capabilities> {
    let f = ffmpeg()?;
    if let Some(c) = CAPS.read().get(&f) {
        return Ok(c.clone());
    }
    let list = |what: &str| -> Result<BTreeSet<String>> {
        let mut c = command(&f);
        c.args(["-hide_banner", what]);
        let o = output(c, 4 << 20)?;
        Ok(String::from_utf8_lossy(&o).lines().filter_map(|l| l.split_whitespace().nth(1)).map(String::from).collect())
    };
    let mut c =
        Capabilities { encoders: list("-encoders")?, decoders: list("-decoders")?, filters: list("-filters")?, ..Default::default() };
    let mut h = command(&f);
    h.args(["-hide_banner", "-hwaccels"]);
    c.hwaccels =
        String::from_utf8_lossy(&output(h, 1 << 20)?).lines().skip(1).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    let candidates: Vec<String> = c
        .encoders
        .iter()
        .filter(|e| {
            ["_nvenc", "_qsv", "_amf", "_videotoolbox", "_vaapi"].iter().any(|s| e.ends_with(s))
                && ["h264", "hevc", "av1"].iter().any(|p| e.starts_with(p))
        })
        .cloned()
        .collect();
    let tests: Vec<_> = candidates
        .into_iter()
        .map(|e| {
            let f = f.clone();
            std::thread::spawn(move || {
                let mut t = command(&f);
                t.args(["-hide_banner", "-nostdin", "-v", "error"]);
                if e.ends_with("_vaapi") {
                    t.args(["-vaapi_device", "/dev/dri/renderD128"]);
                }
                t.args([
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=gray:s=320x240:d=0.2:r=10",
                    "-vf",
                    if e.ends_with("_vaapi") { "format=nv12,hwupload" } else { "format=yuv420p" },
                ]);
                t.args(["-c:v", &e, "-f", "null", "-"]);
                output(t, 1 << 20).is_ok().then_some(e)
            })
        })
        .collect();
    c.hardware = tests.into_iter().filter_map(|t| t.join().ok().flatten()).collect();
    CAPS.write().insert(f, c.clone());
    Ok(c)
}
