//! Decoded sound of the media files.
//!
//! Every file becomes 48 kHz stereo 32-bit float in the cache folder. Heavy processing (noise reduction, equalizer,
//! compression, pitch, tempo) is applied by FFmpeg to the part that a clip uses and cached the same way.

use super::{RATE, Sample};
use crate::{
    anim,
    error::{Error, Result},
    ffmpeg,
    jobs::Cancel,
    model::{AudioProps, Clip, Media},
    time::to_samples,
};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct Pcm {
    file: Mutex<(File, i64, Vec<Sample>)>,
    pub frames: i64,
}
const BLOCK: i64 = 16_384;

impl Pcm {
    pub fn open(p: &Path) -> Result<Pcm> {
        let f = File::open(p)?;
        let frames = (f.metadata()?.len() / 8) as i64;
        Ok(Pcm { file: Mutex::new((f, i64::MIN, vec![])), frames })
    }
    /// Copies samples from `start`. Outside the file there is silence.
    pub fn read(&self, start: i64, out: &mut [Sample]) -> Result<()> {
        let mut g = self.file.lock();
        let (file, at, block) = &mut *g;
        let mut i = 0;
        while i < out.len() {
            let pos = start + i as i64;
            if pos < 0 || pos >= self.frames {
                let n = if pos < 0 { (-pos).min((out.len() - i) as i64) as usize } else { out.len() - i };
                out[i..i + n].fill([0.0; 2]);
                i += n;
                continue;
            }
            let b = pos.div_euclid(BLOCK) * BLOCK;
            if *at != b {
                let n = BLOCK.min(self.frames - b) as usize;
                block.resize(n, [0.0; 2]);
                file.seek(SeekFrom::Start(b as u64 * 8))?;
                file.read_exact(bytemuck::cast_slice_mut(block))?;
                *at = b;
            }
            let o = (pos - b) as usize;
            let n = (block.len() - o).min(out.len() - i);
            out[i..i + n].copy_from_slice(&block[o..o + n]);
            i += n;
        }
        Ok(())
    }
}

/// A clip's sound, ready for the mixer
#[derive(Clone)]
pub struct Prepared {
    pub pcm: Arc<Pcm>,
    /// Position in the media of the first sample
    pub offset: i64,
    /// Samples of the media per stored sample. Not 1 when the tempo was already changed.
    pub rate: f64,
}

pub struct Store {
    pub dir: PathBuf,
    open: Mutex<HashMap<PathBuf, Arc<Pcm>>>,
    busy: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
}

/// Level in dB of the quietest tenth of a recording, which is the noise between the words. Digital silence does not count.
fn noise_floor(p: &Pcm) -> Result<f64> {
    let block = RATE as usize / 20;
    let mut b = vec![[0.0; 2]; block];
    // At most two minutes spread over the recording
    let blocks = p.frames / block as i64;
    let every = (blocks / 2400).max(1);
    let mut l = vec![];
    for i in (0..blocks).step_by(every as usize) {
        p.read(i * block as i64, &mut b)?;
        let e = b.iter().map(|s| (s[0] * s[0] + s[1] * s[1]) as f64 / 2.0).sum::<f64>() / block as f64;
        if e > 1e-10 {
            l.push(10.0 * e.log10());
        }
    }
    l.sort_by(f64::total_cmp);
    Ok(l.get(l.len() / 10).copied().unwrap_or(-60.0))
}

fn filters(a: &AudioProps, tempo: f64) -> Vec<String> {
    let mut f: Vec<String> = vec![];
    if a.denoise > 0.0 {
        f.push(format!("afftdn=nr={:.1}:nf=FLOOR", 6.0 + a.denoise.min(1.0) * 34.0));
    }
    if a.voice {
        f.extend([
            "highpass=f=85".into(),
            "equalizer=f=250:t=q:w=1:g=-2.5".into(),
            "equalizer=f=3200:t=q:w=1:g=3.5".into(),
            "equalizer=f=9000:t=q:w=0.8:g=2".into(),
        ]);
        f.push("acompressor=threshold=-22dB:ratio=3:attack=8:release=160:makeup=2".into());
    }
    for (g, spec) in a.eq.iter().zip(["bass=f=110", "equalizer=f=500:t=q:w=0.9", "equalizer=f=2500:t=q:w=0.9", "treble=f=8000"]) {
        if *g != 0.0 {
            f.push(format!("{spec}:g={:.2}", g.clamp(-24.0, 24.0)));
        }
    }
    if a.compress > 0.0 {
        let c = a.compress.min(1.0);
        f.push(format!(
            "acompressor=threshold={:.1}dB:ratio={:.2}:attack=12:release=200:makeup={:.2}",
            -8.0 - 24.0 * c,
            1.5 + 4.5 * c,
            1.0 + 1.6 * c
        ));
    }
    let mut t = tempo;
    if a.pitch != 0.0 {
        let k = 2f64.powf(a.pitch.clamp(-24.0, 24.0) / 12.0);
        f.push(format!("asetrate={}", (RATE as f64 * k).round()));
        f.push(format!("aresample={RATE}"));
        t /= (RATE as f64 * k).round() / RATE as f64;
    }
    while t < 0.5 {
        f.push("atempo=0.5".into());
        t /= 0.5;
    }
    while t > 2.0 {
        f.push("atempo=2.0".into());
        t /= 2.0;
    }
    if (t - 1.0).abs() > 1e-6 {
        f.push(format!("atempo={t:.8}"));
    }
    if a.limit {
        f.push("alimiter=limit=0.94:attack=4:release=60:level=0".into());
    }
    f
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir, open: Mutex::default(), busy: Mutex::default() }
    }

    fn base_path(&self, m: &Media) -> PathBuf {
        self.dir.join(format!("{}.pcm", m.fingerprint))
    }

    /// File, first sample, rate and filters for a clip
    fn plan(&self, c: &Clip, m: &Media) -> (PathBuf, i64, i64, f64, Vec<String>) {
        let tempo = if c.preserve_pitch && c.ramp.is_empty() && !c.freeze { c.speed } else { 1.0 };
        let f = filters(&c.audio, tempo);
        if f.is_empty() {
            return (self.base_path(m), 0, i64::MAX, 1.0, f);
        }
        // Ten-second steps, so that small trims find the finished file again
        let step = 10 * RATE as i64;
        let from = (to_samples(c.source_in, RATE) - 2 * RATE as i64).max(0) / step * step;
        let to = (to_samples(c.source_in + anim::consumed(c, c.duration), RATE) + 2 * RATE as i64 + step - 1) / step * step;
        let mut h = Sha256::new();
        h.update(format!("1|{}|{from}|{to}|{}", m.fingerprint, f.join(",")));
        let name = crate::media::probe::hex(&h.finalize()[..16]);
        (self.dir.join(format!("{name}.pcm")), from, to - from, tempo, f)
    }

    fn load(&self, p: &Path) -> Option<Arc<Pcm>> {
        let mut o = self.open.lock();
        if let Some(x) = o.get(p) {
            return Some(x.clone());
        }
        let x = Arc::new(Pcm::open(p).ok()?);
        if o.len() > 200 {
            o.clear();
        }
        o.insert(p.into(), x.clone());
        Some(x)
    }

    /// The sound of a clip if it is ready
    pub fn get(&self, c: &Clip, m: &Media) -> Option<Prepared> {
        let (path, offset, _, rate, _) = self.plan(c, m);
        self.load(&path).map(|pcm| Prepared { pcm, offset, rate })
    }

    pub fn base(&self, m: &Media, cancel: &Cancel, progress: &mut (dyn FnMut(f64) + Send)) -> Result<Arc<Pcm>> {
        let path = self.base_path(m);
        self.make(&path, cancel, |tmp| {
            let mut c = ffmpeg::base()?;
            ffmpeg::guard(&mut c).arg("-i").arg(ffmpeg::url(Path::new(&m.path)));
            // Keeps sound that starts later than the picture in place.
            c.args([
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-af",
                "aresample=async=1:first_pts=0",
                "-ac",
                "2",
                "-ar",
                "48000",
                "-c:a",
                "pcm_f32le",
                "-f",
                "f32le",
                "-y",
            ])
            .arg(ffmpeg::url(tmp));
            let total = crate::time::seconds(m.duration).max(0.1);
            ffmpeg::run(c, cancel, |s| progress(s / total)).map(drop)
        })
    }

    /// Decodes and processes what a clip needs, unless it is in the cache already.
    pub fn prepare(&self, c: &Clip, m: &Media, cancel: &Cancel, progress: &mut (dyn FnMut(f64) + Send)) -> Result<Prepared> {
        if let Some(p) = self.get(c, m) {
            return Ok(p);
        }
        let base = self.base(m, cancel, progress)?;
        let (path, offset, len, rate, f) = self.plan(c, m);
        if f.is_empty() {
            return Ok(Prepared { pcm: base, offset, rate });
        }
        let source = self.base_path(m);
        let mut f = f.join(",");
        if f.contains("FLOOR") {
            f = f.replace("FLOOR", &format!("{:.0}", (noise_floor(&base)? + 7.0).clamp(-80.0, -20.0)));
        }
        let pcm = self.make(&path, cancel, |tmp| {
            let mut c = ffmpeg::base()?;
            c.args([
                "-f",
                "f32le",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-ss",
                &format!("{}", offset as f64 / RATE as f64),
                "-t",
                &format!("{}", len as f64 / RATE as f64),
                "-i",
            ])
            .arg(ffmpeg::url(&source));
            c.args(["-af", &f, "-ac", "2", "-ar", "48000", "-c:a", "pcm_f32le", "-f", "f32le", "-y"]).arg(ffmpeg::url(tmp));
            ffmpeg::run(c, cancel, |_| {}).map(drop)
        })?;
        Ok(Prepared { pcm, offset, rate })
    }

    /// Writes to a temporary file first, so that a cancelled run never leaves half a result.
    fn make(&self, path: &Path, cancel: &Cancel, write: impl FnOnce(&Path) -> Result<()>) -> Result<Arc<Pcm>> {
        let turn = self.busy.lock().entry(path.into()).or_default().clone();
        let _mine = turn.lock();
        if let Some(p) = self.load(path) {
            return Ok(p);
        }
        cancel.check()?;
        std::fs::create_dir_all(&self.dir)?;
        // Another process may work on the same sound, so the name is its own.
        let tmp = path.with_extension(format!("{}.part", uuid::Uuid::new_v4().simple()));
        let r = write(&tmp).and_then(|_| Ok(std::fs::rename(&tmp, path)?));
        if r.is_err() {
            drop(std::fs::remove_file(&tmp));
        }
        r?;
        self.load(path).ok_or_else(|| Error::Audio("The decoded sound could not be opened.".into()))
    }

    pub fn forget(&self) {
        self.open.lock().clear();
    }
}
