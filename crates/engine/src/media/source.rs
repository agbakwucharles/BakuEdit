//! Reads single frames of a file, by number, through FFmpeg.

use crate::{
    error::{Error, Result},
    ffmpeg::{self, Guard, Messages},
    model::{Media, MediaKind},
    time::Ticks,
};
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    io::Read,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, sync_channel},
    },
};

/// Premultiplied RGBA
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Key {
    path: PathBuf,
    w: u32,
    h: u32,
    frame: i64,
}

struct Decoder {
    _child: Guard,
    rx: Receiver<Vec<u8>>,
    next: i64,
    messages: Messages,
}

#[derive(Default)]
struct Lane {
    decoder: Option<Decoder>,
    /// What the decoder reads
    of: Option<(PathBuf, u32, u32)>,
    last_wanted: i64,
    used: u64,
}

/// Frames of all sources, limited by memory. Each clip has its own decoder, so that two clips of one file do not fight over it.
pub struct Sources {
    lanes: HashMap<String, Lane>,
    cache: HashMap<Key, (Arc<Frame>, u64)>,
    bytes: usize,
    pub limit: usize,
    pub hardware: bool,
    clock: u64,
    /// Last frame that exists, once the end of a stream was seen
    ends: HashMap<PathBuf, i64>,
}

const MAX_DECODERS: usize = 10;
const AHEAD: usize = 3;

impl Sources {
    pub fn new(limit: usize, hardware: bool) -> Self {
        Sources { lanes: HashMap::new(), cache: HashMap::new(), bytes: 0, limit, hardware, clock: 0, ends: HashMap::new() }
    }

    pub fn cached_bytes(&self) -> usize {
        self.bytes
    }

    pub fn clear(&mut self) {
        self.lanes.clear();
        self.cache.clear();
        self.ends.clear();
        self.bytes = 0;
    }

    /// The frame on screen at source position `t`, scaled to `w` × `h`.
    pub fn frame(&mut self, lane: &str, m: &Media, path: &str, t: Ticks, w: u32, h: u32) -> Result<Arc<Frame>> {
        self.clock += 1;
        let path = PathBuf::from(path);
        let still = matches!(m.kind, MediaKind::Image | MediaKind::Svg);
        let mut want = if still { 0 } else { m.fps.ticks_to_frame(t.max(0)).min((m.fps.frames_in(m.duration) - 1).max(0)) };
        if let Some(e) = self.ends.get(&path) {
            want = want.min(*e);
        }
        let key = |frame| Key { path: path.clone(), w, h, frame };
        if let Some((f, used)) = self.cache.get_mut(&key(want)) {
            *used = self.clock;
            if let Some(l) = self.lanes.get_mut(lane) {
                l.last_wanted = want;
            }
            return Ok(f.clone());
        }
        if !path.is_file() {
            return Err(Error::NotFound(format!("The media file {}", path.display())));
        }
        if m.kind == MediaKind::Svg {
            let f = Arc::new(crate::shape::render_svg(&path, w, h)?);
            self.store(key(0), f.clone());
            return Ok(f);
        }
        if self.lanes.len() >= MAX_DECODERS && !self.lanes.contains_key(lane) {
            let oldest = self.lanes.iter().min_by_key(|(_, l)| l.used).map(|(k, _)| k.clone());
            oldest.map(|k| self.lanes.remove(&k));
        }
        let of = (path.clone(), w, h);
        let mut l = self.lanes.remove(lane).unwrap_or_default();
        l.used = self.clock;
        if l.of.as_ref() != Some(&of) {
            l.decoder = None;
            l.of = Some(of);
            l.last_wanted = want;
        }
        let reach = (m.fps.as_f64() * 1.2) as i64;
        let near = l.decoder.as_ref().is_some_and(|d| d.next <= want && want - d.next <= reach);
        // Playing backwards: decode a run up to the wanted frame and keep all of it.
        let backwards = !still && want < l.last_wanted && l.last_wanted - want <= 4;
        let mut from = want;
        if !near {
            if backwards {
                from = (want - reach.clamp(8, 32)).max(0);
            }
            l.decoder = Some(self.open(m, &path, from, w, h, still)?);
        }
        l.last_wanted = want;
        let keep_all = backwards && !near;
        let mut found = None;
        let mut last: Option<(i64, Arc<Frame>)> = None;
        loop {
            let d = l.decoder.as_mut().expect("open");
            match d.rx.recv() {
                Ok(data) => {
                    let n = d.next;
                    d.next += 1;
                    let f = Arc::new(Frame { w, h, data });
                    if n == want {
                        found = Some(f.clone());
                    }
                    if keep_all || n == want {
                        self.store(key(n), f.clone());
                    }
                    last = Some((n, f));
                    if n >= want {
                        break;
                    }
                }
                Err(_) => {
                    // The stream ended early: hold its last frame, as players do.
                    if let Some((n, f)) = last.take() {
                        self.ends.insert(path.clone(), n);
                        self.store(key(n), f.clone());
                        found = Some(f);
                        break;
                    }
                    let message = l.decoder.as_mut().map(|d| d.messages.text()).unwrap_or_default();
                    if from == 0 {
                        return Err(Error::Ffmpeg(format!("{}: {}", m.name, ffmpeg::explain(&message))));
                    }
                    from = if want - from < 2 { (want - reach.max(2)).max(0) } else { 0 };
                    l.decoder = Some(self.open(m, &path, from, w, h, still)?);
                }
            }
        }
        if still {
            l.decoder = None;
        }
        self.lanes.insert(lane.into(), l);
        found.ok_or_else(|| Error::Ffmpeg(format!("{}: frame {want} is missing", m.name)))
    }

    /// Closes decoders of clips that are no longer in use.
    pub fn retain(&mut self, live: impl Fn(&str) -> bool) {
        self.lanes.retain(|k, _| live(k));
    }

    fn store(&mut self, k: Key, f: Arc<Frame>) {
        let size = f.data.len();
        if self.cache.insert(k, (f, self.clock)).is_none() {
            self.bytes += size;
        }
        while self.bytes > self.limit && self.cache.len() > 2 {
            let Some(old) = self.cache.iter().min_by_key(|(_, (_, u))| *u).map(|(k, _)| k.clone()) else { break };
            if let Some((f, _)) = self.cache.remove(&old) {
                self.bytes -= f.data.len();
            }
        }
    }

    fn open(&self, m: &Media, path: &std::path::Path, from: i64, w: u32, h: u32, still: bool) -> Result<Decoder> {
        let mut c = ffmpeg::base()?;
        if self.hardware && !still && !m.has_alpha {
            c.args(["-hwaccel", "auto"]);
        }
        if m.has_alpha && matches!(m.video_codec.as_str(), "vp9" | "vp8") {
            // FFmpeg's own VP9 decoder ignores the alpha channel.
            let lib = if m.video_codec == "vp9" { "libvpx-vp9" } else { "libvpx" };
            if ffmpeg::capabilities()?.decoders.contains(lib) {
                c.args(["-c:v", lib]);
            }
        }
        if from > 0 {
            // A quarter of a frame early, so that rounding can never skip the wanted frame.
            let s = (from as f64 - 0.25) / m.fps.as_f64();
            c.args(["-ss", &format!("{s:.7}")]);
        }
        ffmpeg::guard(&mut c).arg("-i").arg(ffmpeg::url(path));
        let hdr = super::hdr::filter(m, &mut c)?;
        let matrix = if !hdr.is_empty() {
            ":in_color_matrix=bt2020"
        } else if m.color.starts_with('/') || m.color.starts_with("unknown") {
            if m.height >= 720 { ":in_color_matrix=bt709" } else { ":in_color_matrix=bt601" }
        } else {
            ""
        };
        let matrix = if m.video_codec == "png" || still && hdr.is_empty() { "" } else { matrix };
        let scale = format!("scale={w}:{h}:flags=bicubic+accurate_rnd+full_chroma_int{matrix}{hdr}");
        let f = if still {
            format!("{scale},format=rgba")
        } else {
            format!("fps={}/{}:start_time=0,{scale},format=rgba", m.fps.num, m.fps.den)
        };
        c.args(["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &f]);
        if still {
            c.args(["-frames:v", "1"]);
        }
        c.args(["-f", "rawvideo", "pipe:1"]);
        let mut child = Guard(c.spawn()?);
        let messages = Messages::collect(&mut child.0);
        let mut out = child.0.stdout.take().expect("piped");
        let (tx, rx) = sync_channel(AHEAD);
        let size = w as usize * h as usize * 4;
        let alpha = m.has_alpha;
        std::thread::spawn(move || {
            loop {
                let mut b = vec![0u8; size];
                if out.read_exact(&mut b).is_err() {
                    break;
                }
                if alpha {
                    premultiply(&mut b);
                }
                if tx.send(b).is_err() {
                    break;
                }
            }
        });
        Ok(Decoder { _child: child, rx, next: from, messages })
    }
}

pub fn premultiply(b: &mut [u8]) {
    for p in b.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
    }
}

pub type SharedSources = Arc<Mutex<Sources>>;
