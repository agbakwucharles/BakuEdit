//! Playback and recording devices

use super::{RATE, Sample};
use crate::error::{Error, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::Mutex;
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Devices {
    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
}

fn name(d: &cpal::Device) -> String {
    d.description().map(|d| d.name().to_string()).unwrap_or_default()
}
pub fn devices() -> Devices {
    let h = cpal::default_host();
    let list = |i: Vec<cpal::Device>| {
        let mut v: Vec<String> = i.iter().map(name).filter(|n| !n.is_empty()).collect();
        v.dedup();
        v
    };
    Devices {
        outputs: h.output_devices().map(|d| list(d.collect())).unwrap_or_default(),
        inputs: h.input_devices().map(|d| list(d.collect())).unwrap_or_default(),
    }
}

#[derive(Default)]
pub struct Queue {
    samples: Mutex<VecDeque<Sample>>,
    /// Samples at 48 kHz that the device has taken
    pub played: AtomicU64,
    pub running: AtomicBool,
    pub underruns: AtomicU64,
}
impl Queue {
    pub fn push(&self, s: &[Sample]) {
        self.samples.lock().extend(s);
    }
    pub fn len(&self) -> usize {
        self.samples.lock().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn clear(&self) {
        let mut s = self.samples.lock();
        s.clear();
        self.played.store(0, Ordering::Release);
    }
}

pub struct Output {
    _stream: cpal::Stream,
    pub queue: Arc<Queue>,
    pub failed: Arc<AtomicBool>,
}

impl Output {
    pub fn open(wanted: &str) -> Result<Output> {
        let e = |x: cpal::Error| Error::Audio(x.to_string());
        let h = cpal::default_host();
        let chosen = if wanted.is_empty() { None } else { h.output_devices().map_err(e)?.find(|d| name(d) == wanted) };
        let d = chosen.or_else(|| h.default_output_device()).ok_or_else(|| Error::Audio("No playback device was found.".into()))?;
        let mut c = d.default_output_config().map_err(e)?;
        if c.sample_rate() != RATE
            && let Ok(mut l) = d.supported_output_configs()
            && let Some(x) = l.find_map(|r| {
                if r.channels() == c.channels() && r.sample_format() == cpal::SampleFormat::F32 {
                    r.try_with_sample_rate(RATE)
                } else {
                    None
                }
            })
        {
            c = x;
        }
        let queue = Arc::new(Queue::default());
        let failed = Arc::new(AtomicBool::new(false));
        let (q, f) = (queue.clone(), failed.clone());
        let channels = c.channels() as usize;
        let ratio = RATE as f64 / c.sample_rate() as f64;
        let mut phase = 0.0;
        let mut a: Sample = [0.0; 2];
        let mut b: Sample = [0.0; 2];
        let mut fill = move |n: usize, put: &mut dyn FnMut(usize, Sample)| {
            if !q.running.load(Ordering::Acquire) {
                (0..n).for_each(|i| put(i, [0.0; 2]));
                (a, b, phase) = ([0.0; 2], [0.0; 2], 0.0);
                return;
            }
            let mut s = q.samples.lock();
            let mut taken = 0;
            let mut short = false;
            for i in 0..n {
                phase += ratio;
                while phase >= 1.0 {
                    phase -= 1.0;
                    a = b;
                    match s.pop_front() {
                        Some(x) => {
                            b = x;
                            taken += 1;
                        }
                        None => {
                            b = [0.0; 2];
                            short = true;
                        }
                    }
                }
                let k = phase as f32;
                put(i, if ratio == 1.0 { b } else { [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k] });
            }
            // Still under the lock, so that a jump cannot fall between the two.
            q.played.fetch_add(taken, Ordering::Release);
            drop(s);
            if short {
                q.underruns.fetch_add(1, Ordering::Relaxed);
            }
        };
        let on_error = move |x: cpal::Error| {
            log::warn!("audio output: {x}");
            f.store(true, Ordering::Release);
        };
        macro_rules! open {
            ($t:ty, $conv:expr) => {
                d.build_output_stream::<$t, _, _>(
                    c.config(),
                    move |o, _| {
                        let n = o.len() / channels;
                        fill(n, &mut |i, s| {
                            for (k, v) in o[i * channels..(i + 1) * channels].iter_mut().enumerate() {
                                #[allow(clippy::redundant_closure_call)]
                                let x = $conv(if channels == 1 {
                                    (s[0] + s[1]) * 0.5
                                } else if k < 2 {
                                    s[k]
                                } else {
                                    0.0
                                });
                                *v = x;
                            }
                        });
                    },
                    on_error,
                    None,
                )
            };
        }
        let stream = match c.sample_format() {
            cpal::SampleFormat::F32 => open!(f32, |v: f32| v),
            cpal::SampleFormat::I16 => open!(i16, |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16),
            cpal::SampleFormat::I32 => open!(i32, |v: f32| (v.clamp(-1.0, 1.0) as f64 * 2147483647.0) as i32),
            x => return Err(Error::Audio(format!("The playback device uses the unsupported format {x}."))),
        }
        .map_err(e)?;
        stream.play().map_err(e)?;
        Ok(Output { _stream: stream, queue, failed })
    }
}

/// Records the microphone into a WAV file until it is stopped.
pub struct Recorder {
    stream: Option<cpal::Stream>,
    writer: Arc<Mutex<Option<WavWriter>>>,
    pub level: Arc<AtomicU64>,
    pub path: std::path::PathBuf,
}
struct WavWriter {
    file: std::io::BufWriter<std::fs::File>,
    bytes: u32,
    channels: u16,
    rate: u32,
}
impl WavWriter {
    fn header(&self) -> Vec<u8> {
        let mut h = vec![];
        let align = self.channels * 4;
        h.extend(b"RIFF");
        h.extend((36 + self.bytes).to_le_bytes());
        h.extend(b"WAVEfmt ");
        h.extend(16u32.to_le_bytes());
        h.extend(3u16.to_le_bytes());
        h.extend(self.channels.to_le_bytes());
        h.extend(self.rate.to_le_bytes());
        h.extend((self.rate * align as u32).to_le_bytes());
        h.extend(align.to_le_bytes());
        h.extend(32u16.to_le_bytes());
        h.extend(b"data");
        h.extend(self.bytes.to_le_bytes());
        h
    }
}

impl Recorder {
    pub fn start(wanted: &str, path: &std::path::Path) -> Result<Recorder> {
        use std::io::Write;
        let e = |x: cpal::Error| Error::Audio(format!("{x}. Check that BakuEdit may use the microphone."));
        let h = cpal::default_host();
        let chosen = if wanted.is_empty() { None } else { h.input_devices().map_err(e)?.find(|d| name(d) == wanted) };
        let d = chosen.or_else(|| h.default_input_device()).ok_or_else(|| Error::Audio("No microphone was found.".into()))?;
        let c = d.default_input_config().map_err(e)?;
        let mut w = WavWriter {
            file: std::io::BufWriter::new(std::fs::File::create(path)?),
            bytes: 0,
            channels: c.channels(),
            rate: c.sample_rate(),
        };
        let head = w.header();
        w.file.write_all(&head)?;
        let writer = Arc::new(Mutex::new(Some(w)));
        let level = Arc::new(AtomicU64::new(0));
        let (w2, l2) = (writer.clone(), level.clone());
        let put = move |s: &mut dyn Iterator<Item = f32>| {
            let mut top = 0f32;
            if let Some(w) = w2.lock().as_mut() {
                for v in s {
                    top = top.max(v.abs());
                    // Classic WAV files end at 4 GB.
                    if w.bytes < u32::MAX - 64 && w.file.write_all(&v.to_le_bytes()).is_ok() {
                        w.bytes += 4;
                    }
                }
            }
            l2.store(top.to_bits() as u64, Ordering::Relaxed);
        };
        let on_error = |x: cpal::Error| log::warn!("audio input: {x}");
        let stream = match c.sample_format() {
            cpal::SampleFormat::F32 => {
                d.build_input_stream::<f32, _, _>(c.config(), move |b, _| put(&mut b.iter().copied()), on_error, None)
            }
            cpal::SampleFormat::I16 => {
                d.build_input_stream::<i16, _, _>(c.config(), move |b, _| put(&mut b.iter().map(|v| *v as f32 / 32768.0)), on_error, None)
            }
            cpal::SampleFormat::I32 => d.build_input_stream::<i32, _, _>(
                c.config(),
                move |b, _| put(&mut b.iter().map(|v| (*v as f64 / 2147483648.0) as f32)),
                on_error,
                None,
            ),
            x => return Err(Error::Audio(format!("The microphone uses the unsupported format {x}."))),
        }
        .map_err(e)?;
        stream.play().map_err(e)?;
        Ok(Recorder { stream: Some(stream), writer, level, path: path.into() })
    }
    pub fn stop(mut self) -> Result<std::path::PathBuf> {
        use std::io::{Seek, Write};
        self.stream.take();
        if let Some(mut w) = self.writer.lock().take() {
            let head = w.header();
            w.file.seek(std::io::SeekFrom::Start(0))?;
            w.file.write_all(&head)?;
            w.file.flush()?;
        }
        Ok(self.path.clone())
    }
}
