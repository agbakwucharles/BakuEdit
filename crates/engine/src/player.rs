//! Plays a project. One thread mixes sound ahead of time, another draws pictures. The sound card sets the pace,
//! and without one the system clock does. Nothing here runs on the thread of the interface.

use crate::{
    audio::{
        RATE,
        mixer::{Mixer, Peak, sounding},
        output::Output,
        store::Store,
    },
    error::Result,
    jobs::Jobs,
    model::Project,
    scene::{ClipBox, Options, Renderer},
    time::{Ticks, from_samples, to_samples},
};
use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Lines of the preview. 0 means the size of the project.
    pub height: u32,
    pub proxies: bool,
    pub plain: bool,
    pub hardware: bool,
    /// Megabytes for decoded frames
    pub memory: usize,
    pub device: String,
    pub volume: f64,
}
impl Default for Config {
    fn default() -> Self {
        Config { height: 540, proxies: true, plain: false, hardware: false, memory: 512, device: String::new(), volume: 1.0 }
    }
}

#[derive(Default)]
pub struct Picture {
    pub serial: u64,
    pub time: Ticks,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub playing: bool,
    pub time: Ticks,
    pub rate: f64,
    pub drawn: u64,
    pub dropped: u64,
    /// Milliseconds for the last picture
    pub cost: f64,
    pub cached_mb: f64,
    pub peaks: HashMap<String, [f32; 2]>,
    pub preparing: usize,
    pub warnings: Vec<String>,
    pub error: Option<String>,
    pub audio: bool,
}

struct Shared {
    project: Option<Arc<Project>>,
    sequence: String,
    config: Config,
    playing: bool,
    rate: f64,
    looped: bool,
    range: (Ticks, Ticks),
    /// Where playback began
    origin: Ticks,
    started: Instant,
    /// Position while paused
    time: Ticks,
    /// Counts changes, so that threads notice them
    change: u64,
    /// Counts seeks and starts
    jump: u64,
    /// The last jump that the sound thread has followed. Until then the clock stands still.
    ready: u64,
    has_audio: bool,
    status: Status,
    stop: bool,
}

pub struct Player {
    shared: Mutex<Shared>,
    wake: Condvar,
    picture: Mutex<Arc<Picture>>,
    fresh: Condvar,
    store: Arc<Store>,
    jobs: Arc<Jobs>,
    queue: Mutex<Option<Arc<crate::audio::output::Queue>>>,
    preparing: Mutex<HashSet<String>>,
    restart_audio: AtomicBool,
    boxes: Mutex<Option<Renderer>>,
}

impl Player {
    pub fn new(store: Arc<Store>, jobs: Arc<Jobs>) -> Arc<Player> {
        let p = Arc::new(Player {
            shared: Mutex::new(Shared {
                project: None,
                sequence: String::new(),
                config: Config::default(),
                playing: false,
                rate: 1.0,
                looped: false,
                range: (0, 0),
                origin: 0,
                started: Instant::now(),
                time: 0,
                change: 0,
                jump: 0,
                ready: 0,
                has_audio: false,
                status: Status::default(),
                stop: false,
            }),
            wake: Condvar::new(),
            picture: Mutex::default(),
            fresh: Condvar::new(),
            store,
            jobs,
            queue: Mutex::default(),
            preparing: Mutex::default(),
            restart_audio: AtomicBool::new(false),
            boxes: Mutex::default(),
        });
        let (a, b) = (p.clone(), p.clone());
        std::thread::Builder::new().name("preview-picture".into()).spawn(move || a.pictures()).expect("start a thread");
        std::thread::Builder::new().name("preview-sound".into()).spawn(move || b.sound()).expect("start a thread");
        p
    }

    pub fn load(self: &Arc<Self>, p: Project, sequence: &str) {
        let p = Arc::new(p);
        {
            let mut s = self.shared.lock();
            s.project = Some(p.clone());
            s.sequence = sequence.into();
            s.change += 1;
        }
        self.wake.notify_all();
        self.prepare(&p, sequence);
    }

    /// Decodes sound that the project needs, in the background.
    fn prepare(self: &Arc<Self>, p: &Project, sequence: &str) {
        for (c, m) in sounding(p, sequence) {
            if self.store.get(&c, &m).is_some() || !std::path::Path::new(&m.path).is_file() {
                continue;
            }
            let key = format!("{}{:?}{}{}{}", m.fingerprint, c.audio, c.speed, c.source_in / 7_000_000_000, c.duration / 7_000_000_000);
            if !self.preparing.lock().insert(key.clone()) {
                continue;
            }
            let (me, store) = (self.clone(), self.store.clone());
            self.jobs.start("sound", format!("Preparing the sound of {}", m.name), move |h| {
                let r = store.prepare(&c, &m, &h.cancel, &mut |x| h.progress(x, "Decoding"));
                me.preparing.lock().remove(&key);
                me.shared.lock().change += 1;
                r.map(|_| serde_json::Value::Null)
            });
        }
    }

    pub fn configure(&self, c: Config) {
        let mut s = self.shared.lock();
        if s.config.device != c.device {
            self.restart_audio.store(true, Ordering::Release);
        }
        s.config = c;
        s.change += 1;
        drop(s);
        self.wake.notify_all();
    }

    pub fn play(&self, from: Ticks, rate: f64, looped: bool, range: Option<(Ticks, Ticks)>) {
        let mut s = self.shared.lock();
        let end = s.project.as_ref().and_then(|p| p.sequence(&s.sequence)).map_or(0, |q| q.duration());
        s.range = range.unwrap_or((0, end));
        s.rate = if rate == 0.0 || !rate.is_finite() { 1.0 } else { rate.clamp(-8.0, 8.0) };
        s.looped = looped;
        s.origin = if s.rate > 0.0 && from >= s.range.1 { s.range.0 } else { from };
        s.time = s.origin;
        s.started = Instant::now();
        s.playing = s.range.1 > s.range.0;
        s.status.dropped = 0;
        s.status.drawn = 0;
        s.jump += 1;
        s.change += 1;
        drop(s);
        self.wake.notify_all();
    }
    pub fn pause(&self) -> Ticks {
        let mut s = self.shared.lock();
        if s.playing {
            s.time = self.clock(&s).0;
            s.playing = false;
            s.jump += 1;
            s.change += 1;
        }
        let t = s.time;
        drop(s);
        self.wake.notify_all();
        t
    }
    pub fn seek(&self, t: Ticks) {
        let mut s = self.shared.lock();
        s.time = t.max(0);
        s.origin = s.time;
        s.started = Instant::now();
        s.jump += 1;
        s.change += 1;
        drop(s);
        self.wake.notify_all();
    }

    /// Position now, and whether the end was reached
    fn clock(&self, s: &Shared) -> (Ticks, bool) {
        if !s.playing {
            return (s.time, false);
        }
        if s.ready != s.jump {
            return (s.origin, false);
        }
        let played = self.queue.lock().as_ref().filter(|_| s.has_audio).map(|q| q.played.load(Ordering::Acquire));
        let went = match played {
            Some(n) => (from_samples(n as i64, RATE) as f64 * s.rate.signum()) as Ticks,
            None => (s.started.elapsed().as_secs_f64() * s.rate * crate::time::TICKS_PER_SECOND as f64) as Ticks,
        };
        let went = if played.is_some() { (went as f64 * s.rate.abs()) as Ticks } else { went };
        let t = s.origin + went;
        let (a, b) = s.range;
        if s.looped && b > a {
            return (a + (t - a).rem_euclid(b - a), false);
        }
        (t.clamp(a.min(s.origin), b), t >= b && s.rate > 0.0 || t <= a && s.rate < 0.0)
    }

    pub fn status(&self) -> Status {
        let s = self.shared.lock();
        let mut out = s.status.clone();
        out.playing = s.playing;
        out.time = self.clock(&s).0;
        out.rate = s.rate;
        out.audio = s.has_audio;
        if !s.playing {
            out.peaks.clear();
        }
        out.preparing = self.preparing.lock().len();
        out
    }

    /// The newest picture, as soon as it is newer than `after`
    pub fn picture(&self, after: u64, wait: Duration) -> Arc<Picture> {
        let mut g = self.picture.lock();
        if g.serial <= after {
            self.fresh.wait_for(&mut g, wait);
        }
        g.clone()
    }

    pub fn boxes(&self, t: Ticks) -> Result<Vec<ClipBox>> {
        let (p, q) = {
            let s = self.shared.lock();
            (s.project.clone(), s.sequence.clone())
        };
        let Some(p) = p else { return Ok(vec![]) };
        let mut g = self.boxes.lock();
        if g.is_none() {
            *g = Some(Renderer::new(1 << 20, false)?);
        }
        g.as_mut().expect("created").boxes(&p, &q, t)
    }

    pub fn stop(&self) {
        self.shared.lock().stop = true;
        self.wake.notify_all();
    }

    fn pictures(self: Arc<Self>) {
        let mut renderer: Option<Renderer> = None;
        let mut seen = u64::MAX;
        let mut last = i64::MIN;
        let mut serial = 0;
        let mut last_size = (0, 0);
        let mut last_jump = 0;
        loop {
            let (project, sequence, config, t, playing, jump) = {
                let mut s = self.shared.lock();
                while !s.stop && (s.project.is_none() || (s.change == seen && !s.playing)) {
                    self.wake.wait_for(&mut s, Duration::from_millis(500));
                }
                if s.stop {
                    return;
                }
                let (t, over) = self.clock(&s);
                if over {
                    s.playing = false;
                    s.time = t;
                    s.jump += 1;
                    s.change += 1;
                }
                seen = s.change;
                (s.project.clone().expect("checked"), s.sequence.clone(), s.config.clone(), t, s.playing, s.jump)
            };
            let fps = project.settings.fps;
            // The end of a sequence shows its last frame, not the emptiness behind it.
            let end = project.sequence(&sequence).map_or(0, |q| q.duration());
            let t = if t >= end && end > 0 && !playing { (end - 1).max(0).max(t.min(end - 1)) } else { t };
            let n = fps.ticks_to_frame(t);
            if playing && n == last && jump == last_jump {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            let began = Instant::now();
            let r = match &mut renderer {
                Some(r) => r,
                None => match Renderer::new(config.memory << 20, config.hardware) {
                    Ok(r) => renderer.insert(r),
                    Err(e) => {
                        self.shared.lock().status.error = Some(e.to_string());
                        std::thread::sleep(Duration::from_secs(1));
                        continue;
                    }
                },
            };
            r.sources.limit = config.memory << 20;
            // A jump decodes everything since the last key frame. With graphics hardware each of those frames would be
            // copied back, which makes a jump several times slower.
            r.sources.hardware = config.hardware && playing;
            let (w, h) = preview_size(&project, config.height);
            if (w, h) != last_size {
                r.gpu.trim();
                last_size = (w, h);
            }
            let o = Options { proxies: config.proxies, plain: config.plain, ..Default::default() };
            let mut rgba = Vec::new();
            let done = r
                .frame(&project, &sequence, fps.frame_to_ticks(n), w, h, &o)
                .and_then(|(enc, tex)| r.gpu.clone().submit(enc, &tex, false).read_into(&mut rgba));
            {
                let mut s = self.shared.lock();
                if playing && jump == last_jump && last != i64::MIN {
                    s.status.dropped += (n - last).unsigned_abs().saturating_sub(1).min(1000);
                }
                s.status.drawn += 1;
                s.status.cost = began.elapsed().as_secs_f64() * 1000.0;
                s.status.cached_mb = r.sources.cached_bytes() as f64 / 1e6;
                s.status.warnings = r.warnings.clone();
                s.status.error = done.as_ref().err().map(|e| e.to_string());
            }
            if done.is_ok() {
                serial += 1;
                *self.picture.lock() = Arc::new(Picture { serial, time: fps.frame_to_ticks(n), w, h, rgba });
                self.fresh.notify_all();
            }
            last = n;
            last_jump = jump;
        }
    }

    fn sound(self: Arc<Self>) {
        let mut out: Option<Output> = None;
        let mut tried: Option<Instant> = None;
        let mut mixer = Mixer::new(self.store.clone());
        let mut jump = 0;
        let mut cursor = 0i64;
        let mut silent = false;
        loop {
            let (project, sequence, playing, rate, looped, range, now_jump, origin, volume, stop) = {
                let mut s = self.shared.lock();
                if !s.playing && s.jump == jump && !s.stop {
                    self.wake.wait_for(&mut s, Duration::from_millis(300));
                }
                (s.project.clone(), s.sequence.clone(), s.playing, s.rate, s.looped, s.range, s.jump, s.origin, s.config.volume, s.stop)
            };
            if stop {
                return;
            }
            if self.restart_audio.swap(false, Ordering::AcqRel) || out.as_ref().is_some_and(|o| o.failed.load(Ordering::Acquire)) {
                out = None;
                tried = None;
                *self.queue.lock() = None;
                self.shared.lock().has_audio = false;
            }
            // The device opens with the first playback, so that BakuEdit never holds it while idle.
            if playing && out.is_none() && tried.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                tried = Some(Instant::now());
                let device = self.shared.lock().config.device.clone();
                match Output::open(&device) {
                    Ok(o) => {
                        *self.queue.lock() = Some(o.queue.clone());
                        out = Some(o);
                        // Continue from here on the clock of the device.
                        let mut s = self.shared.lock();
                        s.origin = self.clock(&s).0;
                        s.has_audio = true;
                        s.jump += 1;
                        continue;
                    }
                    Err(e) => log::warn!("playing without sound: {e}"),
                }
            }
            let Some(o) = &out else {
                if now_jump != jump {
                    jump = now_jump;
                    let mut s = self.shared.lock();
                    s.started = Instant::now();
                    s.ready = jump;
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            if now_jump != jump {
                jump = now_jump;
                o.queue.running.store(false, Ordering::Release);
                o.queue.clear();
                cursor = to_samples(origin, RATE);
                mixer.seek(cursor);
                silent = rate < 0.0;
                self.shared.lock().ready = jump;
            }
            if !playing {
                continue;
            }
            let Some(p) = project else { continue };
            // A quarter of a second ahead is enough to survive a slow moment, and short enough to follow edits.
            if o.queue.len() < RATE as usize / 4 {
                let n = 1024usize;
                let mut take = (n as f64 * rate.abs()).round() as usize;
                let end = to_samples(range.1, RATE);
                if looped && cursor >= end {
                    cursor = to_samples(range.0, RATE);
                    mixer.seek(cursor);
                }
                if looped {
                    take = take.min((end - cursor).max(1) as usize);
                }
                let m = if silent { Ok(vec![[0.0; 2]; take]) } else { mixer.read(&p, &sequence, take) };
                match m {
                    Ok(mut s) => {
                        cursor += take as i64;
                        if rate.abs() != 1.0 {
                            let want = (s.len() as f64 / rate.abs()).round().max(1.0) as usize;
                            s = (0..want)
                                .map(|i| {
                                    let x = i as f64 * rate.abs();
                                    let k = (x as usize).min(s.len() - 1);
                                    let f = (x - k as f64) as f32;
                                    let (a, b) = (s[k], s[(k + 1).min(s.len() - 1)]);
                                    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
                                })
                                .collect();
                        }
                        for x in &mut s {
                            x[0] *= volume as f32;
                            x[1] *= volume as f32;
                        }
                        o.queue.push(&s);
                        let peaks = mixer.peaks.iter().map(|(k, Peak(l, r))| (k.clone(), [*l, *r])).collect();
                        self.shared.lock().status.peaks = peaks;
                    }
                    Err(e) => {
                        log::warn!("mixing: {e}");
                        o.queue.push(&vec![[0.0; 2]; n]);
                    }
                }
                if !o.queue.running.load(Ordering::Acquire) && o.queue.len() >= 2048 {
                    o.queue.running.store(true, Ordering::Release);
                }
            } else {
                std::thread::sleep(Duration::from_millis(4));
            }
        }
    }
}

pub fn preview_size(p: &Project, height: u32) -> (u32, u32) {
    let s = &p.settings;
    // "540p" counts the shorter side, so vertical videos are not tiny.
    let short = s.width.min(s.height);
    let k = if height == 0 { 1.0 } else { (height as f64 / short as f64).min(1.0) };
    (((s.width as f64 * k / 2.0).round() as u32 * 2).max(2), ((s.height as f64 * k / 2.0).round() as u32 * 2).max(2))
}
