//! Turns a project and a point in time into a picture. The preview, the thumbnails and the export all come through here.

mod color;
mod place;

pub use color::{Lut, curve_table, parse_cube};
pub use place::{ClipBox, Mat};

use crate::{
    anim::{self, Pose, clock, value},
    defs::{EFFECTS, GRADE, TRANSITIONS},
    error::{Error, Result},
    gpu::{Gpu, Tex, Uniforms},
    media::source::{Frame, Sources},
    model::{self, *},
    shape,
    text::{self, Layout, Phase},
    time::Ticks,
};
use std::{collections::HashMap, sync::Arc};
use wgpu::CommandEncoder;

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Report a missing file as an error. The preview shows a notice instead.
    pub strict: bool,
    pub proxies: bool,
    /// Keep transparency instead of painting the background
    pub transparent: bool,
    /// Leave out effects and colors, to compare
    pub plain: bool,
}

struct Layer {
    tex: Tex,
    /// Size on the canvas at scale 1, in pixels
    w: f64,
    h: f64,
    shift: f64,
}

pub struct Renderer {
    pub gpu: Arc<Gpu>,
    pub sources: Sources,
    layouts: HashMap<String, Arc<Layout>>,
    pictures: HashMap<(String, Phase), (Tex, u64)>,
    curves: HashMap<String, Tex>,
    luts: HashMap<String, Arc<color::LoadedLut>>,
    masks: HashMap<String, crate::ai::segment::MaskFile>,
    tick: u64,
    pub warnings: Vec<String>,
}

struct Ctx<'a> {
    p: &'a Project,
    o: &'a Options,
    w: u32,
    h: u32,
    depth: usize,
}
impl Ctx<'_> {
    fn wh(&self) -> (f64, f64) {
        (self.w as f64, self.h as f64)
    }
}

impl Renderer {
    pub fn new(memory: usize, hardware: bool) -> Result<Renderer> {
        Ok(Renderer {
            gpu: Gpu::get()?,
            sources: Sources::new(memory, hardware),
            layouts: HashMap::new(),
            pictures: HashMap::new(),
            curves: HashMap::new(),
            luts: HashMap::new(),
            masks: HashMap::new(),
            tick: 0,
            warnings: vec![],
        })
    }

    /// Draws one frame of a sequence at `w` × `h`.
    pub fn frame(&mut self, p: &Project, sequence: &str, t: Ticks, w: u32, h: u32, o: &Options) -> Result<(CommandEncoder, Tex)> {
        self.tick += 1;
        self.warnings.clear();
        if w > self.gpu.max_size || h > self.gpu.max_size {
            return Err(Error::Gpu(format!("This graphics adapter draws pictures up to {} pixels wide.", self.gpu.max_size)));
        }
        let q = p.sequence(sequence).ok_or_else(|| Error::NotFound("The sequence".into()))?;
        let mut enc = self.gpu.encoder();
        let c = Ctx { p, o, w, h, depth: 0 };
        let bg = if o.transparent { [0.0; 4] } else { model::color(&p.settings.background) };
        let tex = self.sequence(&mut enc, &c, q, t, bg)?;
        if self.pictures.len() > 96 {
            let limit = self.tick.saturating_sub(120);
            self.pictures.retain(|_, (_, used)| *used > limit);
        }
        if self.layouts.len() > 256 {
            self.layouts.clear();
        }
        Ok((enc, tex))
    }

    /// Convenience for thumbnails and tests
    pub fn pixels(&mut self, p: &Project, sequence: &str, t: Ticks, w: u32, h: u32, o: &Options) -> Result<Vec<u8>> {
        let (enc, tex) = self.frame(p, sequence, t, w, h, o)?;
        let mut out = vec![];
        self.gpu.clone().submit(enc, &tex, o.transparent).read_into(&mut out)?;
        Ok(out)
    }

    fn fill(&self, enc: &mut CommandEncoder, c: [f32; 4], w: u32, h: u32) -> Tex {
        self.gpu.pass(enc, "fs_fill", Uniforms::with(&[c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]), [None; 3], w, h)
    }

    fn sequence(&mut self, enc: &mut CommandEncoder, c: &Ctx, q: &Sequence, t: Ticks, bg: [f32; 4]) -> Result<Tex> {
        let mut canvas = self.fill(enc, bg, c.w, c.h);
        if c.depth > 16 {
            return Ok(canvas);
        }
        for track in q.tracks.iter().filter(|k| !k.hidden && k.kind != TrackKind::Audio) {
            match active(track, t) {
                Active::None => {}
                Active::One(clip) => canvas = self.clip(enc, c, clip, t - clip.start, canvas)?,
                Active::Transition { from, to, spec, x } => {
                    let blank = self.fill(enc, [0.0; 4], c.w, c.h);
                    let mut side = |me: &mut Self, clip: Option<&Clip>| match clip {
                        Some(k) => me.clip(enc, c, k, t - k.start, blank.clone()),
                        None => Ok(blank.clone()),
                    };
                    let (a, b) = (side(self, from)?, side(self, to)?);
                    let def = TRANSITIONS
                        .get(&spec.kind)
                        .ok_or_else(|| Error::Invalid(format!("The transition “{}” is not known.", spec.kind)))?;
                    let mut u = Uniforms::with(&def.values(|k| spec.params.get(k).copied()));
                    u.size[2] = c.h as f32 / 1000.0;
                    u.t = [0.0, anim::ease(&spec.ease, x) as f32, 0.0, 0.0];
                    let mix = self.gpu.pass(enc, &format!("tr_{}", def.shader), u, [Some(&a), Some(&b), None], c.w, c.h);
                    let blend = to.or(from).map_or(Blend::Normal, |k| k.blend);
                    canvas = self.place(
                        enc,
                        &canvas,
                        &mix,
                        &Mat::scale(c.w as f64, c.h as f64),
                        1.0,
                        blend,
                        &Pose::default(),
                        [0.0, 0.0, 1.0, 1.0],
                    );
                }
            }
        }
        Ok(canvas)
    }

    /// Draws one clip over `canvas`. `t` counts from the start of the clip and may lie outside it during transitions.
    fn clip(&mut self, enc: &mut CommandEncoder, c: &Ctx, clip: &Clip, t: Ticks, canvas: Tex) -> Result<Tex> {
        let inner = t.clamp(0, clip.duration - 1);
        if clip.kind == ClipKind::Adjustment {
            let unit = c.h as f32 / 1000.0;
            let layer = self.process(enc, c, clip, inner, canvas.clone(), unit, None)?;
            let pose = anim::pose(clip, inner);
            let opacity = value(clip, "opacity", inner, clip.transform.opacity) * pose.opacity;
            if clip.masks.is_empty() && pose.wipe >= 1.0 && pose.iris >= 1.0 && clip.blend == Blend::Normal {
                return Ok(self.gpu.pass(
                    enc,
                    "fs_adjust",
                    Uniforms::with(&[opacity as f32]),
                    [Some(&canvas), Some(&layer), None],
                    c.w,
                    c.h,
                ));
            }
            return Ok(self.place(
                enc,
                &canvas,
                &layer,
                &Mat::scale(c.w as f64, c.h as f64),
                opacity,
                clip.blend,
                &pose,
                [0.0, 0.0, 1.0, 1.0],
            ));
        }
        let Some(layer) = self.layer(enc, c, clip, t)? else { return Ok(canvas) };
        let pose = anim::pose(clip, inner);
        let unit = layer.tex.h() as f32 / layer.h as f32 * c.h as f32 / 1000.0;
        let cut = match &clip.cutout {
            Some(k) => self.cutout(c, clip, k, t)?,
            None => None,
        };
        let blur = pose.blur + value(clip, "blur", inner, 0.0).max(0.0);
        let mut place = place::Placement::of(clip, inner, &pose, layer.w, layer.h, layer.shift, c.wh());
        let mut source = layer.tex;
        // A soft edge needs room outside of the letters or the shape.
        if clip.masks.is_empty() && self.floating(c, clip) {
            let room = (self.spread(c, clip, inner).max(blur * 1.5) * unit as f64).ceil().min(self.gpu.max_size as f64 / 4.0);
            if room >= 1.0 {
                let (w, h) = (source.w() as f64, source.h() as f64);
                let (fw, fh) = (w + 2.0 * room, h + 2.0 * room);
                if fw.max(fh) <= self.gpu.max_size as f64 {
                    let none = self.fill(enc, [0.0; 4], fw as u32, fh as u32);
                    source = self.place(
                        enc,
                        &none,
                        &source,
                        &Mat::shift(room, room).then_scale(w, h),
                        1.0,
                        Blend::Normal,
                        &Pose::default(),
                        [0.0, 0.0, 1.0, 1.0],
                    );
                    place.widen(room / w, room / h);
                }
            }
        }
        let mut tex = self.process(enc, c, clip, inner, source, unit, cut)?;
        if blur > 0.05 {
            tex = self.blur(enc, &tex, blur as f32, unit);
        }
        let mut canvas = canvas;
        if let Some(b) = &clip.backdrop {
            canvas = match b.kind {
                BackdropKind::Color => {
                    let f = self.fill(enc, model::color(&b.color), c.w, c.h);
                    self.place(
                        enc,
                        &canvas,
                        &f,
                        &Mat::scale(c.w as f64, c.h as f64),
                        place.opacity,
                        Blend::Normal,
                        &Pose::default(),
                        [0.0, 0.0, 1.0, 1.0],
                    )
                }
                BackdropKind::Blur => {
                    // A quarter of the size is enough for something this soft.
                    let (w, h) = ((c.w / 4).max(2), (c.h / 4).max(2));
                    let k = (w as f64 / layer.w).max(h as f64 / layer.h) * 1.04;
                    let m = Mat::shift((w as f64 - layer.w * k) / 2.0, (h as f64 - layer.h * k) / 2.0).then_scale(layer.w * k, layer.h * k);
                    let none = self.fill(enc, [0.0; 4], w, h);
                    let small = self.place(enc, &none, &tex, &m, 1.0, Blend::Normal, &Pose::default(), [0.0, 0.0, 1.0, 1.0]);
                    let soft = self.blur(enc, &small, b.amount as f32, h as f32 / 1000.0);
                    self.place(
                        enc,
                        &canvas,
                        &soft,
                        &Mat::scale(c.w as f64, c.h as f64),
                        place.opacity,
                        Blend::Normal,
                        &Pose::default(),
                        [0.0, 0.0, 1.0, 1.0],
                    )
                }
            };
        }
        Ok(self.place(enc, &canvas, &tex, &place.matrix, place.opacity, clip.blend, &pose, place.crop))
    }

    /// Whether a clip stands free on the canvas, unlike a video that fills its frame
    fn floating(&self, c: &Ctx, clip: &Clip) -> bool {
        match clip.kind {
            ClipKind::Text | ClipKind::Caption | ClipKind::Shape => true,
            ClipKind::Media => {
                clip.backdrop.is_none() && clip.media.as_deref().and_then(|m| c.p.media_by_id(m)).is_some_and(|m| m.has_alpha)
            }
            _ => false,
        }
    }

    /// How far the effects of a clip reach outside of it, in thousandths of the canvas height. Zero when one of them
    /// depends on the shape of the frame, because a margin would move it.
    fn spread(&self, c: &Ctx, clip: &Clip, t: Ticks) -> f64 {
        if c.o.plain {
            return 0.0;
        }
        let mut sum = 0.0;
        for e in clip.effects.iter().filter(|e| e.enabled) {
            let Some(def) = EFFECTS.get(&e.kind) else { continue };
            let v = |k: &str| {
                def.params
                    .iter()
                    .find(|p| p.key == k)
                    .map_or(0.0, |p| value(clip, &format!("fx.{}.{k}", e.id), t, e.params.get(k).copied().unwrap_or(p.default)))
            };
            sum += match def.shader.as_str() {
                "blur" => v("amount") * 1.5,
                "glow" | "bloom" => v("radius") * 1.5,
                "motion" => v("amount") * 0.55,
                "mirror" | "kaleido" | "vignette" | "lens" | "ripple" | "tilt" | "zoomblur" | "leaks" | "glitch" | "vhs" | "scratches" => {
                    return 0.0;
                }
                _ => 0.0,
            };
        }
        sum
    }

    fn blur(&self, enc: &mut CommandEncoder, tex: &Tex, amount: f32, unit: f32) -> Tex {
        let mut out = tex.clone();
        for i in 0..4 {
            let mut u = Uniforms::with(&[amount]);
            u.size = [0.0, 0.0, unit, i as f32];
            out = self.gpu.pass(enc, "fx_blur", u, [Some(&out), Some(tex), None], tex.w(), tex.h());
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn place(
        &self,
        enc: &mut CommandEncoder,
        canvas: &Tex,
        layer: &Tex,
        m: &Mat,
        opacity: f64,
        blend: Blend,
        pose: &Pose,
        crop: [f64; 4],
    ) -> Tex {
        let Some(i) = m.invert() else { return canvas.clone() };
        if opacity <= 0.0 || crop[0] >= crop[2] || crop[1] >= crop[3] {
            return canvas.clone();
        }
        let mut u = Uniforms::default();
        for r in 0..3 {
            for k in 0..3 {
                u.p[r][k] = i.0[r][k] as f32;
            }
        }
        u.p[3] = [opacity.min(1.0) as f32, blend as i32 as f32, pose.wipe as f32, pose.iris as f32];
        u.p[4] = crop.map(|v| v as f32);
        u.p[5] = [pose.wipe_angle as f32, 0.0, layer.w() as f32, layer.h() as f32];
        self.gpu.pass(enc, "fs_place", u, [Some(canvas), Some(layer), None], canvas.w(), canvas.h())
    }

    /// Keying, color, effects and masks, in this order
    #[allow(clippy::too_many_arguments)]
    fn process(
        &mut self,
        enc: &mut CommandEncoder,
        c: &Ctx,
        clip: &Clip,
        t: Ticks,
        tex: Tex,
        unit: f32,
        cut: Option<(Tex, f32, f32)>,
    ) -> Result<Tex> {
        let (w, h) = (tex.w(), tex.h());
        let mut tex = tex;
        let grade = match clip.grade.as_ref().filter(|_| !c.o.plain) {
            Some(g) => match color::with_filter(g, value(clip, "grade.filter", t, g.filter_amount)) {
                Ok(g) => Some(g),
                Err(e) => {
                    self.trouble(c, e.to_string())?;
                    None
                }
            },
            None => None,
        };
        let grade = grade.as_ref();
        let animated = |k: &str| clip.keyframes.contains_key(&format!("grade.{k}"));
        let graded = grade.is_some_and(|g| {
            g.values.values().any(|v| *v != 0.0) || !g.curves.is_empty() || g.lut.is_some() || GRADE.iter().any(|k| animated(k))
        });
        if clip.chroma.is_some() || graded || cut.is_some() {
            let mut u = Uniforms::default();
            u.size[2] = unit;
            if let Some(k) = &clip.chroma {
                let q = model::color(&k.color);
                u.p[0] = [q[0], q[1], q[2], value(clip, "chroma.similarity", t, k.similarity) as f32];
                u.p[1] = [k.smoothness as f32, k.spill as f32, 1.0, 0.0];
            }
            if let Some((_, grow, feather)) = &cut {
                u.p[1][3] = 1.0;
                u.p[8][3] = *feather;
                u.p[9][0] = *grow;
            }
            let (mut curves, mut lut) = (None, None);
            if let Some(g) = grade.filter(|_| graded) {
                u.p[9][1] = 1.0;
                let v = |k: &str| value(clip, &format!("grade.{k}"), t, g.values.get(k).copied().unwrap_or(0.0)).clamp(-1.0, 1.0) as f32;
                u.p[2] = [v("brightness"), v("contrast"), v("exposure"), v("saturation")];
                u.p[3] = [v("vibrance"), v("temperature"), v("tint"), v("highlights")];
                u.p[4] = [v("shadows"), v("gamma"), v("fade").max(0.0), v("sepia").max(0.0)];
                u.p[5] = [v("red"), v("green"), v("blue"), v("vignette")];
                u.p[6][0] = v("hue");
                u.p[7][3] = v("sharpness");
                if !g.curves.is_empty() {
                    let key = serde_json::to_string(&g.curves)?;
                    let gpu = &self.gpu;
                    if self.curves.len() > 200 {
                        self.curves.clear();
                    }
                    curves = Some(self.curves.entry(key).or_insert_with(|| gpu.upload_curves(&curve_table(&g.curves))).clone());
                    u.p[8][2] = 1.0;
                }
                if let Some(path) = &g.lut {
                    match self.lut(path) {
                        Ok(l) => {
                            u.p[8][0] = value(clip, "grade.lut", t, g.lut_amount).clamp(0.0, 1.0) as f32;
                            u.p[8][1] = l.size as f32;
                            lut = Some(l);
                        }
                        Err(e) => self.trouble(c, format!("LUT: {e}"))?,
                    }
                }
            }
            tex = self.gpu.pass_lut(
                enc,
                "fs_base",
                u,
                [Some(&tex), curves.as_ref(), cut.as_ref().map(|x| &x.0)],
                lut.as_ref().map(|l| &l.view),
                w,
                h,
            );
        }
        for e in clip.effects.iter().filter(|e| e.enabled && !c.o.plain) {
            let Some(def) = EFFECTS.get(&e.kind) else {
                self.trouble(c, format!("The effect “{}” is not known.", e.kind))?;
                continue;
            };
            let values = def.values(|k| {
                Some(value(clip, &format!("fx.{}.{k}", e.id), t, e.params.get(k).copied()?))
                    .or_else(|| clip.keyframes.get(&format!("fx.{}.{k}", e.id)).and_then(|q| anim::keyframes(q, t)))
            });
            let entry = format!("fx_{}", def.shader);
            let source = tex.clone();
            for i in 0..def.passes {
                let mut u = Uniforms::with(&values);
                u.size = [0.0, 0.0, unit, i as f32];
                u.t = [clock(t), 0.0, 0.0, 0.0];
                tex = self.gpu.pass(enc, &entry, u, [Some(&tex), Some(&source), None], w, h);
            }
        }
        if !clip.masks.is_empty() {
            let mut u = Uniforms::default();
            let mut next = 0;
            let list = &clip.masks[..clip.masks.len().min(4)];
            for (i, m) in list.iter().enumerate() {
                let v = |k: &str, d: f64| value(clip, &format!("mask.{}.{k}", m.id), t, d) as f32;
                u.p[i * 3] = [v("x", m.x), v("y", m.y), v("w", m.w), v("h", m.h)];
                let kind = m.kind as i32 as f32;
                u.p[i * 3 + 1] = [v("rotation", m.rotation), v("feather", m.feather), kind, m.invert as u8 as f32];
                if m.kind == MaskKind::Polygon {
                    let n = m.points.len().min(104 - next);
                    if n < 3 {
                        u.p[i * 3 + 1][2] = 0.0;
                        continue;
                    }
                    let (dx, dy) = (u.p[i * 3][0] - m.x as f32, u.p[i * 3][1] - m.y as f32);
                    u.p[i * 3 + 2] = [n as f32, next as f32, 0.0, 0.0];
                    for q in &m.points[..n] {
                        let s = &mut u.p[12 + next / 2];
                        let o = (next % 2) * 2;
                        s[o] = q[0] as f32 + dx;
                        s[o + 1] = q[1] as f32 + dy;
                        next += 1;
                    }
                }
            }
            u.t[3] = list.len() as f32;
            tex = self.gpu.pass(enc, "fs_mask", u, [Some(&tex), None, None], w, h);
        }
        Ok(tex)
    }

    fn trouble(&mut self, c: &Ctx, m: String) -> Result<()> {
        if c.o.strict {
            return Err(Error::Invalid(m));
        }
        if !self.warnings.contains(&m) {
            self.warnings.push(m);
        }
        Ok(())
    }

    fn lut(&mut self, path: &str) -> Result<Arc<color::LoadedLut>> {
        if let Some(l) = self.luts.get(path) {
            return Ok(l.clone());
        }
        let l = parse_cube(&std::fs::read_to_string(path).map_err(|_| Error::NotFound(format!("The LUT file {path}")))?)?;
        let l = Arc::new(color::LoadedLut { size: l.size, view: self.gpu.upload_lut(l.size, &l.rgba) });
        self.luts.insert(path.into(), l.clone());
        Ok(l)
    }

    fn cutout(&mut self, c: &Ctx, clip: &Clip, k: &Cutout, t: Ticks) -> Result<Option<(Tex, f32, f32)>> {
        let Some(m) = clip.media.as_deref().and_then(|m| c.p.media_by_id(m)) else { return Ok(None) };
        if !self.masks.contains_key(&k.cache) {
            match crate::ai::segment::MaskFile::open(&k.cache) {
                Ok(f) => {
                    self.masks.insert(k.cache.clone(), f);
                }
                Err(_) => {
                    self.trouble(c, format!("The subject masks of “{}” are missing. Run the background removal again.", clip.name))?;
                    return Ok(None);
                }
            }
        }
        let f = self.masks.get_mut(&k.cache).expect("just inserted");
        let index = if m.kind == MediaKind::Image { 0 } else { m.fps.ticks_to_frame(anim::picture_time(clip, t)) };
        let (w, h, rgba) = f.read(index)?;
        Ok(Some((self.gpu.upload(w, h, &rgba), k.grow as f32, k.feather as f32)))
    }

    fn text_layout(&mut self, t: &Text, w: f64, h: f64) -> Result<(String, Arc<Layout>)> {
        let key = format!("{w:.1}x{h:.1}{}", serde_json::to_string(t)?);
        if let Some(l) = self.layouts.get(&key) {
            return Ok((key, l.clone()));
        }
        let l = Arc::new(text::layout(t, w as f32, h as f32)?);
        self.layouts.insert(key.clone(), l.clone());
        Ok((key, l))
    }

    fn picture(&mut self, key: (String, Phase), make: impl FnOnce() -> Result<Frame>) -> Result<Tex> {
        if let Some((t, used)) = self.pictures.get_mut(&key) {
            *used = self.tick;
            return Ok(t.clone());
        }
        let f = make()?;
        let t = self.gpu.upload(f.w, f.h, &f.data);
        if !matches!(key.1, Phase::Moving(_)) {
            self.pictures.insert(key, (t.clone(), self.tick));
        }
        Ok(t)
    }

    /// The untransformed content of a clip
    fn layer(&mut self, enc: &mut CommandEncoder, c: &Ctx, clip: &Clip, t: Ticks) -> Result<Option<Layer>> {
        let (cw, ch) = c.wh();
        let boost = place::largest_scale(clip);
        Ok(match clip.kind {
            ClipKind::Media => {
                let id = clip.media.as_deref().unwrap_or("");
                let m = c.p.media_by_id(id).ok_or_else(|| Error::NotFound(format!("The media of “{}”", clip.name)))?;
                if !m.has_video {
                    return Ok(None);
                }
                let (w, h) = place::natural(m.width as f64, m.height as f64, clip.transform.fit, cw, ch, c.p.settings.height as f64);
                if let Some(label) = &m.placeholder {
                    let tex = self.placeholder(label, w, h, id)?;
                    return Ok(Some(Layer { tex, w, h, shift: 0.0 }));
                }
                let k = boost.min(m.width as f64 / w).max(0.01);
                let (dw, dh) = (((w * k).round() as u32).clamp(2, m.width.max(2)), ((h * k).round() as u32).clamp(2, m.height.max(2)));
                let (dw, dh) = if m.kind == MediaKind::Svg {
                    (((w * boost) as u32).clamp(2, 8192), ((h * boost) as u32).clamp(2, 8192))
                } else {
                    (dw, dh)
                };
                let limit = self.gpu.max_size;
                let (dw, dh) = (dw.min(limit), dh.min(limit));
                let proxy = m.proxy.as_deref().filter(|p| c.o.proxies && std::path::Path::new(p).is_file());
                let at = if matches!(m.kind, MediaKind::Image | MediaKind::Svg) { 0 } else { anim::picture_time(clip, t) };
                let lane = format!("{}/{}", clip.id, c.depth);
                match self.sources.frame(&lane, m, proxy.unwrap_or(&m.path), at, dw, dh) {
                    Ok(f) => Some(Layer { tex: self.gpu.upload(f.w, f.h, &f.data), w, h, shift: 0.0 }),
                    Err(e) => {
                        self.trouble(c, e.to_string())?;
                        let tex = self.placeholder(&format!("Missing: {}", m.name), w, h, &format!("missing-{id}"))?;
                        Some(Layer { tex, w, h, shift: 0.0 })
                    }
                }
            }
            ClipKind::Text | ClipKind::Caption => {
                let Some(x) = &clip.text else { return Ok(None) };
                let k = boost.clamp(1.0, 4.0);
                let (key, l) = self.text_layout(x, cw * k, ch * k)?;
                let inner = t.clamp(0, clip.duration - 1);
                let phase = text::phase(x, &l, inner, clip.duration);
                let tex = self.picture((key, phase), || text::draw(x, &l, inner, clip.duration))?;
                Some(Layer { tex, w: l.w as f64 / k, h: l.h as f64 / k, shift: l.shift as f64 / k })
            }
            ClipKind::Shape => {
                let Some(s) = &clip.shape else { return Ok(None) };
                let k = boost.clamp(1.0, 4.0);
                let key = format!("shape{}{}", ch * k, serde_json::to_string(s)?);
                let tex = self.picture((key, Phase::Still), || shape::render(s, (ch * k) as f32).map(|x| x.0))?;
                let (w, h) = (tex.w() as f64 / k, tex.h() as f64 / k);
                Some(Layer { tex, w, h, shift: 0.0 })
            }
            ClipKind::Solid => Some(Layer {
                tex: self.fill(enc, model::color(clip.color.as_deref().unwrap_or("#000000")), c.w, c.h),
                w: cw,
                h: ch,
                shift: 0.0,
            }),
            ClipKind::Sequence => {
                let q = clip
                    .sequence
                    .as_deref()
                    .and_then(|s| c.p.sequence(s))
                    .ok_or_else(|| Error::NotFound(format!("The sequence of “{}”", clip.name)))?;
                let at = anim::picture_time(clip, t);
                let sub = Ctx { depth: c.depth + 1, ..*c };
                Some(Layer { tex: self.sequence(enc, &sub, q, at, [0.0; 4])?, w: cw, h: ch, shift: 0.0 })
            }
            ClipKind::Adjustment => None,
        })
    }

    /// A drawn card in place of media that the user has not chosen yet
    fn placeholder(&mut self, label: &str, w: f64, h: f64, id: &str) -> Result<Tex> {
        let (w, h) = ((w as u32).clamp(16, 4096), (h as u32).clamp(16, 4096));
        let hue = id.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 360;
        self.picture((format!("card{w}x{h}{hue}{label}"), Phase::Still), || place::card(label, w, h, hue))
    }

    /// Outlines of the clips that are visible at `t`, top first, as shares of the canvas. The preview uses them for handles.
    pub fn boxes(&mut self, p: &Project, sequence: &str, t: Ticks) -> Result<Vec<ClipBox>> {
        let q = p.sequence(sequence).ok_or_else(|| Error::NotFound("The sequence".into()))?;
        let (cw, ch) = (p.settings.width as f64, p.settings.height as f64);
        let mut out = vec![];
        for track in q.tracks.iter().rev().filter(|k| !k.hidden && k.kind != TrackKind::Audio) {
            let Some(clip) = track.clips.iter().find(|k| !k.disabled && k.start <= t && t < k.end()) else { continue };
            let at = t - clip.start;
            let (w, h, shift, content) = match clip.kind {
                ClipKind::Media => {
                    let Some(m) = clip.media.as_deref().and_then(|m| p.media_by_id(m)).filter(|m| m.has_video) else { continue };
                    let (w, h) = place::natural(m.width as f64, m.height as f64, clip.transform.fit, cw, ch, ch);
                    (w, h, 0.0, [0.0, 0.0, 1.0, 1.0])
                }
                ClipKind::Text | ClipKind::Caption => {
                    let Some(x) = &clip.text else { continue };
                    let (_, l) = self.text_layout(x, cw, ch)?;
                    let (w, h) = (l.w as f64, l.h as f64);
                    let k = l.content.map(|v| v as f64);
                    (w, h, l.shift as f64, [k[0] / w, k[1] / h, (k[0] + k[2]) / w, (k[1] + k[3]) / h])
                }
                ClipKind::Shape => {
                    let Some(s) = &clip.shape else { continue };
                    let m = shape_margin(s, ch);
                    let (w, h) = (s.w * ch + 2.0 * m, s.h * ch + 2.0 * m);
                    (w, h, 0.0, [m / w, m / h, 1.0 - m / w, 1.0 - m / h])
                }
                ClipKind::Solid | ClipKind::Sequence => (cw, ch, 0.0, [0.0, 0.0, 1.0, 1.0]),
                ClipKind::Adjustment => continue,
            };
            // Without the animation, so that the handles stay still while it plays
            let place = place::Placement::of(clip, at, &Pose::default(), w, h, shift, (cw, ch));
            let r = [
                content[0].max(place.crop[0]),
                content[1].max(place.crop[1]),
                content[2].min(place.crop[2]),
                content[3].min(place.crop[3]),
            ];
            let at = |x: f64, y: f64| {
                let (x, y) = place.matrix.apply(x, y);
                [x / cw, y / ch]
            };
            out.push(ClipBox {
                clip: clip.id.clone(),
                track: track.id.clone(),
                locked: track.locked,
                corners: [at(r[0], r[1]), at(r[2], r[1]), at(r[2], r[3]), at(r[0], r[3])],
                anchor: place.anchor(cw, ch),
                size: [(r[2] - r[0]) * w / cw, (r[3] - r[1]) * h / ch],
            });
        }
        Ok(out)
    }
}

fn shape_margin(s: &Shape, unit: f64) -> f64 {
    let line = if s.stroke.is_some() || s.kind == ShapeKind::Line { s.stroke_width * unit } else { 0.0 };
    (line + 2.0).ceil()
}

pub enum Active<'a> {
    None,
    One(&'a Clip),
    Transition { from: Option<&'a Clip>, to: Option<&'a Clip>, spec: &'a Transition, x: f64 },
}

/// Start and end of the transition at the beginning of `next`
pub fn transition_span(prev: Option<&Clip>, next: &Clip) -> Option<(Ticks, Ticks)> {
    let d = next.transition_in.as_ref()?.duration.min(next.duration);
    match prev {
        Some(p) => {
            let d = d.min(p.duration);
            (d > 0).then_some((next.start - d / 2, next.start - d / 2 + d))
        }
        None => (d > 0).then_some((next.start, next.start + d)),
    }
}

/// What a track shows at `t`
pub fn active(track: &Track, t: Ticks) -> Active<'_> {
    let live = || track.clips.iter().filter(|c| !c.disabled);
    for c in live().filter(|c| c.transition_in.is_some()) {
        let prev = live().find(|p| p.end() == c.start);
        if let Some((a, b)) = transition_span(prev, c)
            && (a..b).contains(&t)
        {
            return Active::Transition {
                from: prev,
                to: Some(c),
                spec: c.transition_in.as_ref().expect("checked"),
                x: (t - a) as f64 / (b - a) as f64,
            };
        }
    }
    let Some(c) = live().find(|c| c.start <= t && t < c.end()) else { return Active::None };
    if let Some(o) = &c.transition_out
        && !live().any(|n| n.start == c.end() && n.transition_in.is_some())
    {
        let d = o.duration.min(c.duration);
        if d > 0 && t >= c.end() - d {
            return Active::Transition { from: Some(c), to: None, spec: o, x: (t - (c.end() - d)) as f64 / d as f64 };
        }
    }
    Active::One(c)
}
