//! Writes a steadier copy of a video into the cache. The original stays as it is.

use crate::{
    error::{Error, Result},
    ffmpeg,
    jobs::Handle,
    model::{Media, MediaKind},
    time::seconds,
};
use std::path::{Path, PathBuf};

pub fn stabilize(dir: &Path, m: &Media, strength: f64, h: &Handle) -> Result<(PathBuf, &'static str)> {
    if m.kind != MediaKind::Video {
        return Err(Error::Invalid("Only videos can be stabilized.".into()));
    }
    let caps = ffmpeg::capabilities()?;
    let s = strength.clamp(0.0, 1.0);
    let two_pass = caps.filters.contains("vidstabdetect") && caps.filters.contains("vidstabtransform");
    let method = if two_pass { "vid.stab" } else { "deshake" };
    std::fs::create_dir_all(dir)?;
    let to = dir.join(format!("{}-steady-{method}-{:.0}.mp4", m.fingerprint, s * 100.0));
    if to.is_file() {
        return Ok((to, method));
    }
    let total = seconds(m.duration).max(0.1);
    let work = tempfile::tempdir()?;
    let input = |c: &mut std::process::Command| {
        ffmpeg::guard(c).arg("-i").arg(ffmpeg::url(Path::new(&m.path)));
        c.current_dir(work.path());
    };
    let filter = if two_pass {
        let mut c = ffmpeg::base()?;
        input(&mut c);
        c.args(["-an", "-vf", "vidstabdetect=shakiness=7:accuracy=15:result=motion.trf", "-f", "null", "-"]);
        ffmpeg::run(c, &h.cancel, |x| h.progress(0.4 * x / total, "Measuring the motion"))?;
        format!("vidstabtransform=input=motion.trf:smoothing={}:optzoom=1:interpol=bicubic,unsharp=5:5:0.4", (8.0 + s * 40.0) as u32)
    } else {
        let r = ((16.0 + s * 48.0) as u32) / 16 * 16;
        // A slight zoom hides the border that moves in.
        format!("deshake=rx={r}:ry={r}:edge=mirror,scale=iw*{z}:ih*{z},crop=iw/{z}:ih/{z}", z = 1.0 + s * 0.06)
    };
    let part = to.with_extension("part.mp4");
    let mut c = ffmpeg::base()?;
    input(&mut c);
    c.args(["-map", "0:V:0", "-map", "0:a:0?", "-vf", &format!("{filter},scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p")]);
    if caps.encoders.contains("libx264") {
        c.args(["-c:v", "libx264", "-preset", "fast", "-crf", "16"]);
    } else {
        c.args(["-c:v", "mpeg4", "-q:v", "2"]);
    }
    c.args(["-c:a", "aac", "-b:a", "256k", "-y"]).arg(ffmpeg::url(&part));
    let start = if two_pass { 0.4 } else { 0.0 };
    if let Err(e) = ffmpeg::run(c, &h.cancel, |x| h.progress(start + (1.0 - start) * x / total, "Writing the steady copy")) {
        drop(std::fs::remove_file(&part));
        return Err(e);
    }
    std::fs::rename(&part, &to)?;
    Ok((to, method))
}
