//! Lays out and draws text. Glyphs stay separate, so characters, words and lines can move on their own.

use crate::{
    anim::ease,
    error::{Error, Result},
    media::source::Frame,
    model::{AccentSide, Align, Ease, Text, Unit, VAlign, color},
    shape::{paint_color, round_rect, shader},
    time::Ticks,
};
use cosmic_text::{
    Attrs, Buffer, CacheKeyFlags, Family, FontSystem, LetterSpacing, Metrics, Shaping, Style, SwashCache, SwashContent, Weight, Wrap,
};
use parking_lot::Mutex;
use std::{collections::BTreeSet, path::Path as FsPath, sync::LazyLock};
use tiny_skia::{FillRule, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

pub(crate) const FONTS: [&[u8]; 8] = [
    include_bytes!("../../../assets/fonts/Inter.ttf"),
    include_bytes!("../../../assets/fonts/Inter-Italic.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono.ttf"),
    include_bytes!("../../../assets/fonts/Anton.ttf"),
    include_bytes!("../../../assets/fonts/Pacifico.ttf"),
    include_bytes!("../../../assets/fonts/PlayfairDisplay.ttf"),
    include_bytes!("../../../assets/fonts/PlayfairDisplay-Italic.ttf"),
    include_bytes!("../../../assets/fonts/Oswald.ttf"),
];
pub const BUNDLED: [&str; 6] = ["Inter", "Playfair Display", "Oswald", "Anton", "Pacifico", "JetBrains Mono"];

struct Engine {
    fonts: FontSystem,
    cache: SwashCache,
}
static ENGINE: LazyLock<Mutex<Engine>> = LazyLock::new(|| {
    let mut fonts = FontSystem::new();
    for f in FONTS {
        fonts.db_mut().load_font_data(f.to_vec());
    }
    fonts.db_mut().set_sans_serif_family("Inter");
    Mutex::new(Engine { fonts, cache: SwashCache::new() })
});

pub fn families() -> Vec<String> {
    let mut e = ENGINE.lock();
    let all: BTreeSet<String> = e
        .fonts
        .db_mut()
        .faces()
        .filter_map(|f| f.families.first().map(|n| n.0.clone()))
        .filter(|n| !n.starts_with('.') && !BUNDLED.contains(&n.as_str()))
        .collect();
    BUNDLED.iter().map(|s| s.to_string()).chain(all).collect()
}

/// Adds the fonts of a file and returns their families.
pub fn load_font(path: &FsPath) -> Result<Vec<String>> {
    let data = std::fs::read(path)?;
    if data.len() > 64 << 20 {
        return Err(Error::Invalid("Font files may be up to 64 MB.".into()));
    }
    let mut e = ENGINE.lock();
    let ids = e.fonts.db_mut().load_font_source(cosmic_text::fontdb::Source::Binary(std::sync::Arc::new(data)));
    if ids.is_empty() {
        return Err(Error::Invalid("The file contains no font that BakuEdit can read.".into()));
    }
    Ok(ids
        .iter()
        .filter_map(|i| e.fonts.db_mut().face(*i).and_then(|f| f.families.first().map(|n| n.0.clone())))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect())
}

struct Glyph {
    path: Option<Path>,
    /// Color glyphs such as emoji
    image: Option<(Pixmap, i32, i32)>,
    x: f32,
    y: f32,
    w: f32,
    unit: [usize; 3],
}

pub struct Layout {
    glyphs: Vec<Glyph>,
    counts: [usize; 3],
    /// First and last glyph of each word
    words: Vec<(usize, usize)>,
    size: f32,
    line: f32,
    /// Size of the whole picture
    pub w: u32,
    pub h: u32,
    /// Box around the text and its background, in pixels of the picture
    pub content: [f32; 4],
    /// How far the picture moves down so that top or bottom aligned text stays in place
    pub shift: f32,
}

fn normalized(t: &Text) -> String {
    let s: String = t.content.chars().filter(|c| !c.is_control() || *c == '\n').take(20_000).collect();
    if t.uppercase { s.to_uppercase() } else { s }
}

/// `cw` and `ch` are the canvas in pixels.
pub fn layout(t: &Text, cw: f32, ch: f32) -> Result<Layout> {
    let mut e = ENGINE.lock();
    let Engine { fonts, cache } = &mut *e;
    let size = (t.size as f32 * ch).clamp(1.0, 4000.0);
    let line = size * t.line_height.clamp(0.5, 5.0) as f32;
    let width = (t.width as f32 * cw).max(size);
    let content = normalized(t);
    let has = fonts.db_mut().faces().any(|f| f.families.iter().any(|n| n.0.eq_ignore_ascii_case(&t.font)));
    let attrs = Attrs::new()
        .family(Family::Name(if has { &t.font } else { "Inter" }))
        .weight(Weight(t.weight.clamp(100, 900) as u16))
        .style(if t.italic { Style::Italic } else { Style::Normal })
        .cache_key_flags(CacheKeyFlags::DISABLE_HINTING);
    let mut attrs = attrs;
    if t.letter_spacing != 0.0 {
        attrs.letter_spacing_opt = Some(LetterSpacing(t.letter_spacing as f32));
    }
    let mut b = Buffer::new(fonts, Metrics::new(size, line));
    b.set_wrap(Wrap::WordOrGlyph);
    b.set_size(Some(width), None);
    b.set_text(
        &content,
        &attrs,
        Shaping::Advanced,
        Some(match t.align {
            Align::Left => cosmic_text::Align::Left,
            Align::Center => cosmic_text::Align::Center,
            Align::Right => cosmic_text::Align::Right,
        }),
    );
    b.shape_until_scroll(fonts, false);
    let pad = (ch * 0.06 + size * (0.6 + t.outline as f32 + t.shadow as f32 * 2.0 + t.padding as f32)).ceil();
    let mut glyphs = vec![];
    let (mut lines, mut words, mut chars) = (0, vec![], 0);
    let (mut x0, mut x1, mut bottom) = (f32::MAX, f32::MIN, 0f32);
    let mut last_word: Option<(usize, usize)> = None;
    for run in b.layout_runs() {
        bottom = bottom.max(run.line_top + run.line_height);
        for g in run.glyphs {
            let blank = run.text.get(g.start..g.end).is_none_or(|s| s.trim().is_empty());
            // Words are counted in the text, so that a word broken over two lines stays one word.
            let ord = run
                .text
                .get(..g.start)
                .map_or(0, |s| s.split_whitespace().count() - usize::from(!s.is_empty() && !s.ends_with(char::is_whitespace) && !blank));
            if blank {
                continue;
            }
            if last_word != Some((run.line_i, ord)) {
                last_word = Some((run.line_i, ord));
                words.push((glyphs.len(), glyphs.len()));
            }
            words.last_mut().expect("pushed").1 = glyphs.len();
            let k = g.physical((0.0, 0.0), 1.0).cache_key;
            let mut p = PathBuilder::new();
            let mut image = None;
            if let Some(cmds) = cache.get_outline_commands(fonts, k) {
                use cosmic_text::Command::*;
                for c in cmds {
                    match c {
                        MoveTo(a) => p.move_to(a.x, -a.y),
                        LineTo(a) => p.line_to(a.x, -a.y),
                        QuadTo(a, b) => p.quad_to(a.x, -a.y, b.x, -b.y),
                        CurveTo(a, b, c) => p.cubic_to(a.x, -a.y, b.x, -b.y, c.x, -c.y),
                        Close => p.close(),
                    }
                }
            }
            let path = p.finish();
            if (path.is_none() || fonts.db_mut().face(g.font_id).is_some_and(|f| f.post_script_name.contains("Emoji")))
                && let Some(i) = cache.get_image(fonts, k).as_ref().filter(|i| i.content == SwashContent::Color)
                && let Some(mut q) = Pixmap::new(i.placement.width, i.placement.height)
            {
                q.data_mut().copy_from_slice(&i.data);
                crate::media::source::premultiply(q.data_mut());
                image = Some((q, i.placement.left, -i.placement.top));
            }
            let x = g.x + g.x_offset * size;
            (x0, x1) = (x0.min(g.x), x1.max(g.x + g.w));
            glyphs.push(Glyph {
                path,
                image,
                x: x + pad,
                y: run.line_y + g.y - g.y_offset * size + pad,
                w: g.w,
                unit: [chars, words.len() - 1, lines],
            });
            chars += 1;
        }
        lines += 1;
    }
    if glyphs.is_empty() {
        (x0, x1, bottom) = (0.0, width, bottom.max(line));
    }
    let edge = if t.background.is_some() || t.accent.is_some() { t.padding as f32 * size } else { size * 0.08 };
    let c = [x0 + pad - edge, pad - edge * 0.6, x1 - x0 + edge * 2.0, bottom + edge * 1.2];
    let (w, h) = ((width + pad * 2.0).ceil(), (bottom + pad * 2.0).ceil());
    let limit = 12_000.0;
    if w > limit || h > limit {
        return Err(Error::Invalid("The text is too large to draw. Reduce its size or length.".into()));
    }
    let shift = match t.valign {
        VAlign::Middle => 0.0,
        VAlign::Top => bottom / 2.0,
        VAlign::Bottom => -bottom / 2.0,
    };
    Ok(Layout { glyphs, counts: [chars, words.len(), lines], words, size, line, w: w as u32, h: h as u32, content: c, shift })
}

/// Which picture of an animated text is visible. Equal phases look the same and share one cached picture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Still,
    Word(i64),
    Moving(Ticks),
}

fn unit_index(u: Unit) -> usize {
    match u {
        Unit::Char => 0,
        Unit::Word => 1,
        Unit::Line => 2,
    }
}

fn spoken(t: &Text, l: &Layout, at: Ticks, duration: Ticks) -> i64 {
    let n = l.words.len() as i64;
    if n == 0 || at < 0 {
        return -1;
    }
    if t.words.len() == l.words.len() {
        return t.words.partition_point(|w| *w <= at) as i64 - 1;
    }
    (at as i128 * n as i128 / duration.max(1) as i128).min(n as i128 - 1) as i64
}

pub fn phase(t: &Text, l: &Layout, at: Ticks, duration: Ticks) -> Phase {
    if let Some(r) = t.reveal.as_ref().filter(|r| r.style != "none") {
        let n = l.counts[unit_index(r.unit)].max(1) as i64;
        let total = r.stagger * (n - 1) + r.duration;
        if at < total || (r.exit && at > duration - total) {
            return Phase::Moving(at);
        }
    }
    if t.highlight.is_some() || t.highlight_background.is_some() { Phase::Word(spoken(t, l, at, duration)) } else { Phase::Still }
}

/// Opacity, offset in font sizes, scale and rotation of one part
fn part(style: &str, p: f64) -> (f32, f32, f32, f32, f32) {
    if p >= 1.0 {
        return (1.0, 0.0, 0.0, 1.0, 0.0);
    }
    if p <= 0.0 {
        return (0.0, 0.0, 0.0, 1.0, 0.0);
    }
    let out = ease(&Ease::Named("easeOut".into()), p) as f32;
    let a = (p * 1.8).min(1.0) as f32;
    match style {
        "type" => (1.0, 0.0, 0.0, 1.0, 0.0),
        "rise" => (a, 0.0, (1.0 - out) * 0.7, 1.0, 0.0),
        "drop" => (a, 0.0, (out - 1.0) * 0.7, 1.0, 0.0),
        "slide" => (a, (out - 1.0) * 0.9, 0.0, 1.0, 0.0),
        "pop" => (a, 0.0, 0.0, ease(&Ease::Bezier([0.3, 1.7, 0.5, 1.0]), p).max(0.01) as f32, 0.0),
        "spin" => (a, 0.0, (1.0 - out) * 0.4, 0.4 + 0.6 * out, (1.0 - out) * -60.0),
        _ => (a, 0.0, 0.0, 1.0, 0.0),
    }
}

pub fn draw(t: &Text, l: &Layout, at: Ticks, duration: Ticks) -> Result<Frame> {
    let mut p = Pixmap::new(l.w.max(1), l.h.max(1)).ok_or_else(|| Error::Invalid("The text has no size.".into()))?;
    let id = Transform::identity();
    let [cx, cy, cw, ch] = l.content;
    let flat = |c: &str| Paint { shader: shader(c, None, 0.0, (0.0, 0.0, 1.0, 1.0)), anti_alias: true, ..Default::default() };
    let mut fill_box = |x: f32, y: f32, w: f32, h: f32, r: f32, c: &str| {
        let mut b = PathBuilder::new();
        round_rect(&mut b, x, y, w, h, r);
        if let Some(q) = b.finish() {
            p.fill_path(&q, &flat(c), FillRule::Winding, id, None);
        }
    };
    let r = t.radius as f32 * l.size;
    if let Some(b) = &t.background {
        fill_box(cx, cy, cw, ch, r, b);
    }
    if let Some(a) = &t.accent {
        let bar = (l.size * 0.12).max(1.0);
        match t.accent_side {
            AccentSide::Left => fill_box(cx, cy, bar, ch, 0.0, a),
            AccentSide::Right => fill_box(cx + cw - bar, cy, bar, ch, 0.0, a),
            AccentSide::Top => fill_box(cx, cy, cw, bar, 0.0, a),
            AccentSide::Bottom => fill_box(cx, cy + ch - bar, cw, bar, 0.0, a),
        }
    }
    let active = if t.highlight.is_some() || t.highlight_background.is_some() { spoken(t, l, at, duration) } else { -1 };
    if let (Some(c), Some((a, z))) = (&t.highlight_background, usize::try_from(active).ok().and_then(|i| l.words.get(i))) {
        let (a, z) = (&l.glyphs[*a], &l.glyphs[*z]);
        if a.y == z.y {
            let e = l.size * 0.16;
            fill_box(a.x - e, a.y - l.size * 0.88, z.x + z.w - a.x + e * 2.0, l.size * 1.16, l.size * 0.18, c);
        }
    }
    // Position and opacity of every glyph
    let mut placed: Vec<(usize, Transform, f32)> = vec![];
    for (i, g) in l.glyphs.iter().enumerate() {
        let (mut a, mut dx, mut dy, mut s, mut rot) = (1.0, 0.0, 0.0, 1.0, 0.0);
        if let Some(r) = t.reveal.as_ref().filter(|r| r.style != "none") {
            let k = unit_index(r.unit);
            let (n, d) = (l.counts[k] as i64, r.duration.max(1) as f64);
            let mut q = (at - r.stagger * g.unit[k] as i64) as f64 / d;
            if r.style == "type" && q >= 0.0 {
                q = 1.0;
            }
            if r.exit {
                q = q.min((duration - at - r.stagger * (n - 1 - g.unit[k] as i64)) as f64 / d);
            }
            (a, dx, dy, s, rot) = part(&r.style, q);
        }
        if a <= 0.0 {
            continue;
        }
        let (mx, my) = (g.w / 2.0, -l.size * 0.35);
        let m = Transform::from_translate(g.x + dx * l.size + mx, g.y + dy * l.size + my)
            .pre_rotate(rot)
            .pre_scale(s, s)
            .pre_translate(-mx, -my);
        placed.push((i, m, a));
    }
    let faded = |c: &str, a: f32| {
        let mut c = color(c);
        c[3] *= a;
        c
    };
    let stroke =
        (t.outline > 0.0).then(|| Stroke { width: t.outline as f32 * l.size * 2.0, line_join: LineJoin::Round, ..Default::default() });
    let solid = |c: [f32; 4]| Paint { shader: tiny_skia::Shader::SolidColor(paint_color(c)), anti_alias: true, ..Default::default() };
    if t.shadow > 0.0 || t.shadow_x != 0.0 && t.shadow_color.len() > 1 && t.shadow >= 0.001 {
        let mut s = Pixmap::new(l.w.max(1), l.h.max(1)).expect("same size");
        let off = Transform::from_translate(t.shadow_x as f32 * l.size, t.shadow_y as f32 * l.size);
        for (i, m, a) in &placed {
            if let Some(q) = &l.glyphs[*i].path {
                let paint = solid(faded(&t.shadow_color, *a));
                s.fill_path(q, &paint, FillRule::Winding, m.post_concat(off), None);
                if let Some(k) = &stroke {
                    s.stroke_path(q, &paint, k, m.post_concat(off), None);
                }
            }
        }
        blur(&mut s, t.shadow as f32 * l.size * 0.5);
        p.draw_pixmap(0, 0, s.as_ref(), &PixmapPaint::default(), id, None);
    }
    if let Some(k) = &stroke {
        for (i, m, a) in &placed {
            if let Some(q) = &l.glyphs[*i].path {
                p.stroke_path(q, &solid(faded(&t.outline_color, *a)), k, *m, None);
            }
        }
    }
    for (i, m, a) in &placed {
        let g = &l.glyphs[*i];
        if let Some((image, x, y)) = &g.image {
            p.draw_pixmap(
                *x,
                *y,
                image.as_ref(),
                &PixmapPaint { opacity: *a, quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() },
                *m,
                None,
            );
            continue;
        }
        let Some(q) = &g.path else { continue };
        let lit = g.unit[1] as i64 == active;
        let paint = match (&t.highlight, &t.gradient) {
            (Some(h), _) if lit => solid(faded(h, *a)),
            (_, Some(end)) => {
                // The gradient covers the text, so it is defined in the picture and moved back into the glyph.
                let mut s = shader(&t.color, Some(end), t.gradient_angle, (cx, cy, cw, ch.min(l.line * l.counts[2] as f32 + l.size)));
                if let Some(inv) = m.invert() {
                    s.transform(inv);
                }
                s.apply_opacity(*a);
                Paint { shader: s, anti_alias: true, ..Default::default() }
            }
            _ => solid(faded(&t.color, *a)),
        };
        p.fill_path(q, &paint, FillRule::Winding, *m, None);
    }
    Ok(Frame { w: p.width(), h: p.height(), data: p.take() })
}

/// Three box blurs, which look like a Gaussian one
fn blur(p: &mut Pixmap, sigma: f32) {
    let r = (sigma * 0.94).round() as usize;
    if r == 0 {
        return;
    }
    let (w, h) = (p.width() as usize, p.height() as usize);
    let d = p.data_mut();
    let mut line = vec![[0u8; 4]; w.max(h)];
    let mut run = |d: &mut [u8], start: usize, step: usize, n: usize| {
        let at = |i: usize| (start + i * step) * 4;
        let mut sum = [0u32; 4];
        let k = (2 * r + 1) as u32;
        for i in 0..=r.min(n - 1) {
            for c in 0..4 {
                sum[c] += d[at(i) + c] as u32;
            }
        }
        for i in 0..n {
            for c in 0..4 {
                line[i][c] = ((sum[c] + k / 2) / k) as u8;
            }
            if i + r + 1 < n {
                for c in 0..4 {
                    sum[c] += d[at(i + r + 1) + c] as u32;
                }
            }
            if i >= r {
                for c in 0..4 {
                    sum[c] -= d[at(i - r) + c] as u32;
                }
            }
        }
        for i in 0..n {
            d[at(i)..at(i) + 4].copy_from_slice(&line[i]);
        }
    };
    for _ in 0..3 {
        for y in 0..h {
            run(d, y * w, 1, w);
        }
        for x in 0..w {
            run(d, x, w, h);
        }
    }
}
