/**
 * Writes templates/builtin.json. Every built-in template is designed here with a few helpers, so that a change of the
 * project format has one place to go. `yarn templates` runs this file, and `bakuedit-cli check` verifies the result.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";

const root = new URL("..", import.meta.url);
const TEXTS = JSON.parse(readFileSync(new URL("presets/text.json", root)));
const SEC = 705_600_000;
const P = [1080, 1920], L = [1920, 1080], S = [1080, 1080], F = [1080, 1350];
const id = (...s) => createHash("sha256").update(s.join("/")).digest("hex").slice(0, 16);
const T = { x: 0, y: 0, scale: 1, scaleX: 1, scaleY: 1, rotation: 0, anchorX: 0.5, anchorY: 0.5, opacity: 1, flipH: false, flipV: false, cropL: 0, cropT: 0, cropR: 0, cropB: 0, fit: "contain" };
const A = { volume: 1, gainDb: 0, pan: 0, muted: false, fadeIn: 0, fadeOut: 0, pitch: 0, eq: [0, 0, 0, 0], denoise: 0, compress: 0, limit: false, voice: false };
const TEXT = { content: "", font: "Inter", weight: 700, italic: false, size: 0.08, color: "#ffffff", gradientAngle: 90, outlineColor: "#000000", outline: 0, shadowColor: "#000000b0", shadow: 0, shadowX: 0, shadowY: 0.05, padding: 0.35, radius: 0.15, accentSide: "left", letterSpacing: 0, lineHeight: 1.2, align: "center", valign: "middle", width: 0.8, uppercase: false };
const SHAPE = { kind: "rectangle", w: 0.3, h: 0.3, fill: "#ef2f2f", angle: 90, strokeWidth: 0.01, radius: 0, sides: 5 };
const ANIM = new Map(JSON.parse(readFileSync(new URL("presets/animations.json", root))).map((a) => [a.id, a]));

class Board {
  constructor(name, [w, h], fps, background) {
    Object.assign(this, { name, w, h, fps, k: Math.min(w, h) / h, media: [], tracks: [], n: 0, slots: 0 });
    this.settings = { width: w, height: h, fps: { num: fps, den: 1 }, background, masterVolume: 1, limiter: true };
  }
  t = (sec) => Math.ceil((Math.round(sec * this.fps) * SEC) / this.fps);
  /** Tracks appear in the order of their first use, bottom first. */
  track(name, kind) {
    let t = this.tracks.find((x) => x.name === name);
    if (!t) this.tracks.push((t = { id: id(this.name, "t", name), kind, name, locked: false, muted: false, solo: false, hidden: false, height: kind === "audio" ? 48 : kind === "text" || kind === "adjustment" ? 34 : 60, volume: 1, pan: 0, clips: [] }));
    return t;
  }
  clip(track, trackKind, kind, name, at, d, o = {}) {
    const { pos = [0, 0], scale, rotation, opacity, fit, crop, anim = {}, keys, fx, grade, filter, blend, trans, out, mask, field, blur, ...more } = o;
    const [start, stop] = [this.t(at), this.t(at + d)];
    const c = { id: id(this.name, "c", this.n++), name, kind, start, duration: stop - start, disabled: false, sourceIn: 0, speed: 1, reversed: false, freeze: false, preservePitch: true, transform: { ...T, x: pos[0], y: pos[1] }, blend: blend ?? "normal", animations: {}, audio: { ...A }, ...more };
    if (scale !== undefined) c.transform.scale = scale;
    if (rotation !== undefined) c.transform.rotation = rotation;
    if (opacity !== undefined) c.transform.opacity = opacity;
    if (fit) c.transform.fit = fit;
    if (crop) [c.transform.cropL, c.transform.cropT, c.transform.cropR, c.transform.cropB] = crop;
    for (const [slot, v] of Object.entries(anim)) {
      const [preset, sec, intensity = 1, repeat = 0] = Array.isArray(v) ? v : [v];
      if (!ANIM.has(preset)) throw new Error(`No animation ${preset}`);
      c.animations[slot] = { preset, duration: Math.min(c.duration, this.t(sec ?? ANIM.get(preset).duration / (ANIM.get(preset).duration > 1000 ? SEC : 1) ?? 0.5)), intensity, direction: 0, repeat };
    }
    if (keys) c.keyframes = Object.fromEntries(Object.entries(keys).map(([k, l]) => [k, l.map(([sec, v, e = "easeInOut"]) => ({ t: this.t(sec), v, e }))]));
    if (blur) c.keyframes = { ...c.keyframes, blur: blur.map(([sec, v]) => ({ t: this.t(sec), v, e: "easeOut" })) };
    if (fx) c.effects = Object.entries(fx).map(([kind, params], i) => ({ id: id(c.id, i), kind, enabled: true, params }));
    if (grade || filter) c.grade = { values: grade ?? {}, lutAmount: 1, filterAmount: Array.isArray(filter) ? filter[1] : 1, ...(filter ? { filter: Array.isArray(filter) ? filter[0] : filter } : {}) };
    if (mask) c.masks = [{ id: id(c.id, "m"), kind: "rectangle", invert: false, feather: 0, x: 0.5, y: 0.5, w: 1, h: 1, rotation: 0, points: [], ...mask }];
    const tr = (v) => ({ kind: v[0], duration: this.t(v[1] ?? 0.5), ease: "easeInOut", params: v[2] ?? {} });
    if (trans) c.transitionIn = tr(trans);
    if (out) c.transitionOut = tr(out);
    if (field) c.field = field;
    this.track(track, trackKind).clips.push(c);
    return c;
  }
  /** A slot for media of the user. `d` also tells how long the source should be. */
  slot(track, label, at, d, o = {}) {
    const { size = [this.w, this.h], image, use, ...more } = o;
    let m = use && this.media.find((x) => x.placeholder === use);
    if (!m) {
      m = { id: id(this.name, "m", this.media.length), name: label, kind: image ? "image" : "video", path: "", size: 0, fingerprint: "", duration: image ? 0 : this.t(d + 1), width: size[0], height: size[1], fps: { num: this.fps, den: 1 }, hasVideo: true, hasAudio: false, hasAlpha: !!image, channels: 0, sampleRate: 0, videoCodec: "", audioCodec: "", color: "", placeholder: label };
      this.media.push(m);
    }
    return this.clip(track, "video", "media", label, at, d, { fit: "cover", media: m.id, ...more });
  }
  text(track, field, content, at, d, o = {}) {
    const { preset, size, anim, pos, fx, reveal, width, ...rest } = o;
    const p = TEXTS.find((x) => x.id === preset);
    if (preset && !p) throw new Error(`No text style ${preset}`);
    const own = {}, style = {};
    for (const [k, v] of Object.entries(rest)) (k in TEXT || ["gradient", "background", "accent", "highlight", "highlightBackground"].includes(k) ? style : own)[k] = v;
    const base = p?.text ?? {};
    const text = { ...TEXT, ...base, ...style, content, size: (size ?? base.size ?? TEXT.size) * this.k, width: width ?? (this.k < 1 ? 0.88 : (base.width ?? TEXT.width)) };
    if (reveal) text.reveal = { unit: reveal[0], style: reveal[1], duration: this.t(reveal[2]), stagger: this.t(reveal[3]), exit: !!reveal[4] };
    const moves = anim ?? { ...(p?.in ? { in: p.in } : {}), ...(p?.out ? { out: p.out } : {}), ...(p?.loop ? { loop: p.loop } : {}) };
    return this.clip(track, "text", "text", content.split("\n")[0].slice(0, 40), at, d, { text, field, pos: pos ?? [p?.x ?? 0, p?.y ?? 0], anim: moves, fx: fx ?? (p?.effects ? Object.fromEntries(p.effects.map((e) => [e.kind, e.params])) : undefined), ...own });
  }
  /** `w` and `h` are shares of the canvas width and height. */
  shape(track, kind, at, d, [w, h], fill, o = {}) {
    const { stroke, strokeWidth, radius, sides, fill2, angle, square, ...more } = o;
    const s = { ...SHAPE, kind, w: square ? h : (w * this.w) / this.h, h, fill };
    for (const [k, v] of Object.entries({ stroke, strokeWidth, radius, sides, fill2, angle })) if (v !== undefined) s[k] = v;
    return this.clip(track, "overlay", "shape", kind, at, d, { shape: s, ...more });
  }
  solid = (track, color, at, d, o) => this.clip(track, "video", "solid", "Color", at, d, { color, ...o });
  adjust = (at, d, o) => this.clip("Look", "adjustment", "adjustment", "Look", at, d, o);
  music(label = "Your music") {
    const d = this.length() / SEC;
    const m = { id: id(this.name, "m", "music"), name: label, kind: "audio", path: "", size: 0, fingerprint: "", duration: this.t(d), width: 0, height: 0, fps: { num: this.fps, den: 1 }, hasVideo: false, hasAudio: true, hasAlpha: false, channels: 2, sampleRate: 48000, videoCodec: "", audioCodec: "", color: "", placeholder: label };
    this.media.push(m);
    this.tracks.unshift({ ...this.track("Music", "audio") });
    this.tracks = this.tracks.filter((t, i) => t.name !== "Music" || i === 0);
    this.clip("Music", "audio", "media", label, 0, d, { media: m.id, audio: { ...A, volume: 0.8, fadeOut: this.t(1) } });
  }
  length = () => Math.max(...this.tracks.flatMap((t) => t.clips.map((c) => c.start + c.duration)));
}

const all = [];
function template(name, category, description, tags, [size, fps, background], audio, poster, build) {
  const b = new Board(name, size, fps, background);
  build(b);
  b.music();
  for (const t of b.tracks) t.clips.sort((x, y) => x.start - y.start);
  const now = "2026-12-26T00:00:00Z";
  const seq = id(name, "root");
  all.push({
    format: "bakuedit-template", formatVersion: 1, id: name.toLowerCase().replace(/[^a-z0-9]+/g, "-"), name, description, category, tags, author: "BakuEdit", version: "1.0.0", license: "MIT", poster: b.t(poster),
    audio: { categories: audio[0], moods: audio[1], bpm: audio[2] ?? null },
    project: { format: "bakuedit", version: 1, id: id(name, "p"), name, createdAt: now, modifiedAt: now, settings: b.settings, media: b.media, sequences: [{ id: seq, name: "Main", tracks: b.tracks }], root: seq },
  });
}
const list = (n, f) => Array.from({ length: n }, (_, i) => f(i));
const zoom = (d, a = 1, z = 1.1) => ({ scale: [[0, a, "linear"], [d, z]] });

// ---------------------------------------------------------------------------------------------------- Lifestyle

template("Short-form storytelling", "Lifestyle", "A vertical story in five beats: hook, three moments and a pay-off, with large captions.", ["vertical", "story", "captions"], [P, 30, "#0b0b0c"], [["Lo-fi", "Emotional"], ["nostalgic", "warm"], [70, 100]], 1.2, (b) => {
  const lines = ["I almost didn’t go.", "It started like any other day", "Then everything changed", "And I finally understood", "Go. You won’t regret it."];
  [2.5, 3, 3, 3, 3.5].reduce((at, d, i) => {
    b.slot("Story", ["Hook: your strongest moment", "How it began", "The turn", "The insight", "The ending"][i], at, d, { keys: zoom(d, i % 2 ? 1.12 : 1, i % 2 ? 1 : 1.12), trans: i ? [["whipPan", 0.35, { angle: 270 }], ["crossDissolve", 0.5], ["zoomInCut", 0.4], ["fadeWhite", 0.6]][i - 1] : undefined, filter: ["cinematicWarm", 0.6] });
    b.text("Words", `Line ${i + 1}`, lines[i], at + 0.2, d - 0.4, { preset: "socialSubtitle", size: i ? 0.085 : 0.115, pos: [0, i ? 0.22 : 0], ...(i ? {} : { color: "#ffffff", background: "#ef2f2f", weight: 900 }) });
    return at + d;
  }, 0);
});

template("Lifestyle reel", "Lifestyle", "A calm reel with framed pictures, soft paper colors and small handwritten notes.", ["vertical", "calm", "frame"], [P, 30, "#efe7dc"], [["Acoustic", "Relaxing"], ["warm", "gentle"], [80, 110]], 2.4, (b) => {
  const notes = ["slow mornings", "good light", "long walks", "home again"];
  list(4, (i) => {
    const at = i * 2.6, side = i % 2 ? 0.03 : -0.03;
    b.shape("Paper", "rectangle", at, 2.6, [0.86, 0.66], "#ffffff", { radius: 0.01, pos: [side, -0.05], rotation: i % 2 ? 1.6 : -1.6, anim: { in: ["popIn", 0.4, 0.5] } });
    b.slot("Moments", `Moment ${i + 1}`, at, 2.6, { size: [1080, 1440], scale: 0.79, fit: "contain", pos: [side, -0.07], rotation: i % 2 ? 1.6 : -1.6, anim: { in: ["popIn", 0.4, 0.5] }, filter: "warmPortrait" });
    b.text("Notes", `Note ${i + 1}`, notes[i], at + 0.4, 2.2, { font: "Pacifico", weight: 400, size: 0.085, color: "#7a4b32", pos: [0, 0.35], anim: { in: ["fadeIn", 0.5] }, reveal: ["char", "fade", 0.2, 0.04] });
  });
});

template("Animated social introduction", "Social media", "A quick, colorful hello: name, what you do and where to follow you.", ["vertical", "intro", "typography"], [P, 30, "#1b0f3b"], [["Upbeat", "Electronic"], ["bright", "playful"], [110, 130]], 2.8, (b) => {
  b.solid("Base", "#1b0f3b", 0, 7);
  b.shape("Big shapes", "ellipse", 0, 7, [0, 0.62], "#ff4d6d", { square: true, pos: [-0.35, -0.3], anim: { in: ["zoomIn", 0.7], loop: ["floating", 4, 0.8] } });
  b.shape("Small shapes", "ellipse", 0.2, 6.8, [0, 0.4], "#ffb703", { square: true, pos: [0.42, 0.34], anim: { in: ["zoomIn", 0.7], loop: ["floating", 3, 1.2] } });
  b.slot("You", "Your portrait", 0.4, 6.6, { size: [1080, 1080], scale: 0.62, fit: "contain", pos: [0, -0.12], mask: { kind: "ellipse" }, anim: { in: ["popIn", 0.6], loop: ["breathing", 3, 0.5] } });
  b.shape("Ring", "ring", 0.6, 6.4, [0, 0.4], "#ffffff", { square: true, pos: [0, -0.12], strokeWidth: 0.006, anim: { in: ["rotateIn", 0.7], loop: ["rotationLoop", 8, 0.2] } });
  b.text("Hello", "Greeting", "Hi, I’m", 0.9, 1.6, { size: 0.09, weight: 500, pos: [0, 0.17], anim: { in: ["slideInBottom", 0.4], out: ["fadeOut", 0.2] } });
  b.text("Name", "Name", "Riley Chen", 1.1, 5.9, { size: 0.15, weight: 900, pos: [0, 0.235], anim: { in: ["maskReveal", 0.6] } });
  b.text("Hello", "What you do", "I draw tiny worlds", 2.6, 4.4, { size: 0.07, weight: 500, pos: [0, 0.31], reveal: ["word", "rise", 0.35, 0.12] });
  b.text("Follow", "Handle", "@rileydraws", 3.8, 3.2, { preset: "callToAction", size: 0.07, pos: [0, 0.41], background: "#ffb703", color: "#1b0f3b" });
});

template("Photo slideshow", "Lifestyle", "Eight photos with slow movement, soft dissolves and a title at the start and end.", ["photos", "family", "landscape"], [L, 30, "#000000"], [["Emotional", "Acoustic", "Inspirational"], ["tender", "warm"]], 6, (b) => {
  list(8, (i) => b.slot("Photos", `Photo ${i + 1}`, i * 3.5, 3.5, { image: true, trans: i ? [["crossDissolve", 1], ["fadeWhite", 0.8], ["blurCut", 0.8]][i % 3] : undefined, keys: i % 2 ? { scale: [[0, 1.16, "linear"], [3.5, 1.04]], x: [[0, 0.03, "linear"], [3.5, -0.03]] } : { scale: [[0, 1.02, "linear"], [3.5, 1.14]] }, out: i === 7 ? ["fadeBlack", 1.2] : undefined }));
  b.text("Titles", "Title", "Our summer", 0.5, 3, { font: "Playfair Display", size: 0.15, weight: 600, anim: { in: ["blurReveal", 0.9], out: ["fadeOut", 0.5] }, shadow: 0.3 });
  b.text("Subtitle", "Subtitle", "2026", 1, 2.5, { size: 0.045, weight: 500, letterSpacing: 0.4, pos: [0, 0.13], anim: { in: ["fadeIn", 0.6], out: ["fadeOut", 0.5] }, shadow: 0.3 });
  b.text("Titles", "Closing words", "Until next time", 25, 3, { font: "Playfair Display", italic: true, size: 0.1, weight: 500, anim: { in: ["fadeIn", 0.8], out: ["fadeOut", 0.6] }, shadow: 0.3 });
});

template("Daily vlog", "Lifestyle", "Date card, chapters with clock times and friendly labels for an ordinary day.", ["vlog", "chapters", "landscape"], [L, 30, "#141414"], [["Lo-fi", "Upbeat"], ["relaxed", "happy"], [80, 115]], 1.8, (b) => {
  b.slot("Day", "Opening shot", 0, 3.5, { keys: zoom(3.5) });
  b.text("Titles", "Day", "TUESDAY", 0.4, 2.9, { font: "Oswald", size: 0.24, weight: 700, letterSpacing: 0.05, anim: { in: ["slideInBottom", 0.5], out: ["fadeOut", 0.3] }, shadow: 0.25 });
  b.text("Stamps", "Date", "a day in my life", 0.9, 2.4, { font: "Pacifico", weight: 400, size: 0.075, color: "#ffd23f", pos: [0, 0.16], anim: { in: ["fadeIn", 0.5], out: ["fadeOut", 0.3] } });
  [["7:30 AM", "Morning routine"], ["11:00 AM", "Getting things done"], ["4:15 PM", "Out and about"], ["9:00 PM", "Winding down"]].forEach(([time, what], i) => {
    const at = 3.5 + i * 4;
    b.slot("Day", what, at, 4, { trans: [["slideLeft", 0.5], ["pixelDissolve", 0.6], ["push", 0.5], ["crossDissolve", 0.7]][i] });
    b.text("Stamps", `Time ${i + 1}`, time, at + 0.5, 2.8, { font: "JetBrains Mono", size: 0.055, weight: 700, background: "#ffd23f", color: "#141414", padding: 0.4, radius: 0.1, width: 0.3, align: "left", pos: [-0.3, 0.3], anim: { in: ["popIn", 0.35], out: ["shrinkOut", 0.25] } });
    b.text("Titles", `Chapter ${i + 1}`, what, at + 0.7, 2.6, { size: 0.06, weight: 700, width: 0.6, align: "left", pos: [-0.15, 0.4], anim: { in: ["slideInLeft", 0.4], out: ["fadeOut", 0.25] }, shadow: 0.35 });
  });
});

template("Modern vertical montage", "Social media", "Hard cuts, split screens and bold words for fast vertical montages.", ["vertical", "fast", "split screen"], [P, 30, "#000000"], [["Hip-hop", "Electronic"], ["confident", "energetic"], [90, 130]], 5.4, (b) => {
  list(3, (i) => b.slot("Full", `Shot ${i + 1}`, i * 1.2, 1.2, { trans: i ? [["whipPan", 0.25, { angle: 270 }], ["zoomInCut", 0.25]][i - 1] : undefined, keys: zoom(1.2, 1.1, 1) }));
  list(3, (i) => b.slot(`Row ${i + 1}`, `Split ${i + 1}`, 3.6 + i * 0.25, 3 - i * 0.25, { size: [1080, 630], fit: "contain", pos: [0, -0.335 + i * 0.335], anim: { in: [i % 2 ? "slideInRight" : "slideInLeft", 0.35] } }));
  b.slot("Full", "Big moment", 6.6, 2.4, { speed: 1, keys: { scale: [[0, 1.5, "easeOut"], [0.5, 1.05, "linear"], [2.4, 1.15]] } });
  b.text("Words", "Word 1", "THIS", 0, 1.2, { preset: "boldHeadline", size: 0.32 });
  b.text("Words", "Word 2", "IS", 1.2, 1.2, { preset: "boldHeadline", size: 0.4 });
  b.text("Words", "Word 3", "IT", 2.4, 1.2, { preset: "boldHeadline", size: 0.4, color: "#ff5c5c" });
  b.text("Words", "Closing line", "SAVE THIS ONE", 6.9, 2.1, { font: "Anton", weight: 400, size: 0.19, anim: { in: ["zoomOutIn", 0.35] }, shadow: 0.2 });
});

// ---------------------------------------------------------------------------------------------------- Fitness

template("Workout motivation", "Fitness", "Dark, high-contrast shots with slamming headlines and a camera shake on every hit.", ["gym", "vertical", "bold"], [P, 30, "#050505"], [["Fitness and motivation", "Rock"], ["powerful", "aggressive"], [120, 150]], 0.8, (b) => {
  ["WAKE UP", "SHOW UP", "NEVER", "GIVE UP"].forEach((w, i) => {
    const at = i * 1.9;
    b.slot("Shots", `Training shot ${i + 1}`, at, 1.9, { filter: "bleachBypass", grade: { contrast: 0.15 }, keys: zoom(1.9, 1.2, 1.05), trans: i ? ["glitchCut", 0.25, { amount: 0.8 }] : undefined });
    b.text("Words", `Headline ${i + 1}`, w, at + 0.1, 1.7, { font: "Anton", weight: 400, italic: true, size: 0.24, color: i === 3 ? "#ff3b30" : "#ffffff", lineHeight: 0.95, anim: { in: ["zoomOutIn", 0.22, 1.4], out: ["fadeOut", 0.12] } });
  });
  b.slot("Shots", "Final lift", 7.6, 3, { filter: "bleachBypass", keys: zoom(3, 1, 1.12), trans: ["fadeWhite", 0.3], out: ["fadeBlack", 0.6] });
  b.text("Words", "Closing line", "YOUR ONLY LIMIT IS YOU", 7.9, 2.7, { font: "Anton", weight: 400, size: 0.16, reveal: ["word", "pop", 0.2, 0.18], pos: [0, 0.26] });
  b.adjust(0, 10.6, { fx: { vignette: { amount: 0.75 }, grain: { amount: 0.18 }, cameraShake: { amount: 5, speed: 7, rotation: 0.3 } } });
});

template("Powerlifting highlight", "Fitness", "One lift, told properly: athlete card, weight, slow motion and a clean result board.", ["strength", "landscape", "result"], [L, 60, "#0a0a0a"], [["Fitness and motivation", "Cinematic"], ["epic", "powerful"]], 8.4, (b) => {
  b.slot("Lift", "Walk to the platform", 0, 4, { filter: "moody", keys: zoom(4, 1, 1.08) });
  b.shape("Bars", "rectangle", 0.6, 3, [0.46, 0.2], "#c81e1e", { pos: [-0.24, 0.3], anim: { in: ["slideInLeft", 0.4], out: ["slideOutLeft", 0.3] } });
  b.text("Info", "Athlete", "JORDAN REYES", 0.8, 2.7, { font: "Oswald", size: 0.095, weight: 700, align: "left", width: 0.42, pos: [-0.24, 0.27], anim: { in: ["maskReveal", 0.4], out: ["fadeOut", 0.2] } });
  b.text("Details", "Class", "83 kg class  •  Deadlift", 1, 2.5, { size: 0.036, weight: 500, align: "left", width: 0.42, pos: [-0.24, 0.355], anim: { in: ["fadeIn", 0.4], out: ["fadeOut", 0.2] } });
  b.slot("Lift", "The lift, close", 4, 5.5, { ramp: [{ at: 0, speed: 1.6 }, { at: 0.25, speed: 1 }, { at: 0.45, speed: 0.45 }, { at: 0.8, speed: 0.45 }, { at: 1, speed: 1 }], filter: "moody", trans: ["fadeWhite", 0.35] });
  b.text("Info", "Weight", "300 KG", 6.6, 2.9, { font: "Anton", weight: 400, size: 0.3, anim: { in: ["zoomOutIn", 0.3], out: ["fadeOut", 0.3] }, shadow: 0.2, pos: [0, 0.24] });
  b.slot("Lift", "Celebration", 9.5, 4, { filter: "moody", trans: ["directionalBlur", 0.4], out: ["fadeBlack", 0.6] });
  b.shape("Bars", "rectangle", 10, 3.5, [1, 0.17], "#0a0a0ae6", { pos: [0, 0.4], anim: { in: ["slideInBottom", 0.4] } });
  b.text("Info", "Result", "GOOD LIFT  —  NEW PERSONAL BEST", 10.2, 3.3, { font: "Oswald", weight: 600, size: 0.062, width: 0.95, color: "#3fcf78", pos: [0, 0.4], reveal: ["char", "fade", 0.12, 0.02] });
});

template("Training montage", "Fitness", "Nine short shots in a growing grid, then one full-screen finish.", ["grid", "square", "fast"], [S, 30, "#101012"], [["Fitness and motivation", "Electronic"], ["driving", "energetic"], [120, 140]], 3.4, (b) => {
  list(9, (i) => b.slot(`Cell ${i + 1}`, `Exercise ${i + 1}`, i * 0.4, 5 - i * 0.4, { size: [720, 720], fit: "contain", scale: 0.32, pos: [((i % 3) - 1) / 3, (Math.floor(i / 3) - 1) / 3], anim: { in: ["popIn", 0.3] }, filter: i % 2 ? "blackWhite" : "highContrast" }));
  b.slot("Finish", "Finish", 5, 3.2, { size: [1080, 1080], keys: { scale: [[0, 1.3, "easeOut"], [0.6, 1.04, "linear"], [3.2, 1.12]] }, trans: ["zoomInCut", 0.3], filter: "highContrast" });
  b.text("Words", "Program", "12 WEEKS", 5.2, 3, { font: "Anton", weight: 400, size: 0.21, anim: { in: ["slideInLeft", 0.3] }, pos: [0, -0.06], shadow: 0.2 });
  b.text("More words", "Tagline", "no shortcuts", 5.6, 2.6, { size: 0.07, weight: 700, color: "#111114", background: "#d7ff3e", padding: 0.4, radius: 0.1, pos: [0, 0.14], anim: { in: ["slideInRight", 0.3] } });
});

template("Athlete introduction", "Fitness", "A stadium-style player card with number, position and three statistics.", ["sports", "player card", "landscape"], [L, 30, "#0c1424"], [["Hip-hop", "Rock", "Cinematic"], ["confident", "bold"]], 3.6, (b) => {
  b.solid("Base", "#0c1424", 0, 7);
  b.shape("Stripe", "rectangle", 0, 7, [0.6, 1.8], "#e11d48", { fill2: "#7c1230", angle: 90, rotation: 14, pos: [0.28, 0], anim: { in: ["slideInRight", 0.5] } });
  b.text("Number", "Number", "23", 0.3, 6.7, { font: "Anton", weight: 400, size: 0.95, color: "#ffffff18", pos: [0.2, 0], width: 1, anim: { in: ["fadeIn", 0.6], loop: ["drift", 7, 0.5] } });
  b.slot("Player", "Athlete, ideally with a removed background", 0.3, 6.7, { image: true, size: [900, 1080], fit: "contain", pos: [0.25, 0.02], anim: { in: ["slideInRight", 0.6], loop: ["subtleZoom", 7] } });
  b.text("Name", "First name", "SAM", 0.7, 6.3, { font: "Oswald", size: 0.1, weight: 400, letterSpacing: 0.3, align: "left", width: 0.5, pos: [-0.21, -0.27], anim: { in: ["slideInLeft", 0.4] } });
  b.text("Surname", "Last name", "OKAFOR", 0.9, 6.1, { font: "Anton", weight: 400, size: 0.21, align: "left", width: 0.55, pos: [-0.185, -0.12], anim: { in: ["maskReveal", 0.5] } });
  b.text("Position", "Position", "Point guard", 1.2, 5.8, { size: 0.04, weight: 600, align: "left", width: 0.5, pos: [-0.21, 0.02], color: "#fda4af", anim: { in: ["fadeIn", 0.4] } });
  [["24.6", "POINTS"], ["8.1", "ASSISTS"], ["91 %", "FREE THROWS"]].forEach(([v, n], i) => {
    b.text(`Value ${i + 1}`, `Value ${i + 1}`, v, 1.8 + i * 0.25, 5.2 - i * 0.25, { font: "Oswald", weight: 700, size: 0.085, align: "left", width: 0.17, pos: [-0.375 + i * 0.165, 0.2], anim: { in: ["slideInBottom", 0.4] } });
    b.text(`Label ${i + 1}`, `Label ${i + 1}`, n, 1.9 + i * 0.25, 5.1 - i * 0.25, { size: 0.024, weight: 600, letterSpacing: 0.12, color: "#9fb0cc", align: "left", width: 0.17, pos: [-0.375 + i * 0.165, 0.28], anim: { in: ["fadeIn", 0.4] } });
  });
});

// ---------------------------------------------------------------------------------------------------- Business

template("Product showcase", "Business", "A product on a bright stage with three call-outs and a price.", ["product", "shop", "square"], [S, 30, "#f3f1ec"], [["Corporate", "Upbeat"], ["positive", "bright"]], 5, (b) => {
  b.solid("Stage", "#f3f1ec", 0, 9);
  b.shape("Spot", "ellipse", 0, 9, [0, 0.72], "#ffffff", { square: true, fill2: "#e2dccf", anim: { in: ["zoomIn", 0.6], loop: ["breathing", 4, 0.4] } });
  b.slot("Product", "Product on a transparent background", 0.2, 8.8, { image: true, size: [1080, 1080], fit: "contain", scale: 0.62, anim: { in: ["bounceIn", 0.8], loop: ["floating", 3, 0.6] } });
  b.text("Title", "Product name", "Aura Lamp", 0.5, 8.5, { font: "Playfair Display", weight: 700, size: 0.11, color: "#1d1b17", pos: [0, -0.4], reveal: ["char", "rise", 0.3, 0.03] });
  [["Warm light", -0.3, -0.18], ["40 hours of battery", 0.27, 0.0], ["Recycled aluminum", -0.26, 0.2]].forEach(([t, x, y], i) => b.text(`Callout ${i + 1}`, `Feature ${i + 1}`, t, 1.8 + i * 1.1, 7.2 - i * 1.1, { preset: "productCallout", size: 0.037, width: 0.5, pos: [x, y] }));
  b.text("Price", "Price", "from $49", 5.6, 3.4, { size: 0.065, weight: 800, background: "#1d1b17", padding: 0.6, radius: 1, pos: [0, 0.4], anim: { in: ["popIn", 0.4], loop: ["pulse", 1.2, 0.5] } });
});

template("SaaS product demonstration", "Business", "Screen recording in a window frame with numbered steps and a closing call to action.", ["software", "demo", "landscape"], [L, 30, "#0f172a"], [["Technology", "Corporate"], ["modern", "focused"], [100, 125]], 6, (b) => {
  b.shape("Backdrop", "rectangle", 0, 17, [1, 1], "#1e3a8a", { fill2: "#0f172a", angle: 60 });
  b.text("Headline", "Product name", "Meet Flowdesk", 0, 3, { size: 0.12, weight: 800, reveal: ["word", "rise", 0.4, 0.15], anim: { out: ["fadeOut", 0.3] } });
  b.text("Sub", "One sentence", "Your whole team, on one page.", 0.6, 2.4, { size: 0.045, weight: 400, color: "#bfd0f5", pos: [0, 0.12], anim: { in: ["fadeIn", 0.5], out: ["fadeOut", 0.3] } });
  b.shape("Window", "rectangle", 3, 11, [0.78, 0.8], "#e5e9f2", { radius: 0.02, pos: [0, -0.045], anim: { in: ["slideInBottom", 0.6] } });
  list(3, (i) => b.shape(`Dot ${i + 1}`, "ellipse", 3, 11, [0, 0.014], ["#ff5f57", "#febc2e", "#28c840"][i], { square: true, pos: [-0.372 + i * 0.014, -0.42], anim: { in: ["slideInBottom", 0.6] } }));
  ["Create a board in seconds", "Drag work where it belongs", "See progress at a glance"].forEach((t, i) => {
    const at = 3 + [0, 4, 7.5][i], d = [4, 3.5, 3.5][i];
    b.slot("Screen", `Screen recording ${i + 1}`, at, d, { fit: "contain", scale: 0.765, pos: [0, -0.029], ...(i ? { trans: ["crossDissolve", 0.4] } : { anim: { in: ["slideInBottom", 0.6] } }) });
    b.text("Sub", `Step ${i + 1}`, `${i + 1}   ${t}`, at + 0.5, d - 0.7, { size: 0.05, weight: 700, background: "#2563eb", padding: 0.5, radius: 0.4, width: 0.8, pos: [0, 0.43], anim: { in: ["slideInBottom", 0.4], out: ["fadeOut", 0.25] } });
  });
  b.text("Headline", "Call to action", "Start free today", 14, 3, { size: 0.11, weight: 800, anim: { in: ["zoomIn", 0.5] } });
  b.text("Sub", "Address", "flowdesk.example", 14.4, 2.6, { size: 0.05, weight: 600, background: "#2563eb", padding: 0.6, radius: 1, pos: [0, 0.15], anim: { in: ["popIn", 0.4] } });
});

template("Business announcement", "Business", "Serious and clear: headline, date, three key facts and your logo.", ["news", "company", "landscape"], [L, 30, "#ffffff"], [["Corporate", "Inspirational"], ["professional", "optimistic"]], 5.5, (b) => {
  b.solid("Base", "#ffffff", 0, 10);
  b.slot("Picture", "Office or team", 0, 10, { size: [960, 1080], fit: "contain", pos: [0.25, 0], keys: { scale: [[0, 1, "linear"], [10, 1.08]] }, crop: [0, 0, 0, 0], anim: { in: ["maskReveal", 0.7] } });
  b.shape("Panel", "rectangle", 0, 10, [0.52, 1], "#ffffff", { pos: [-0.24, 0] });
  b.shape("Accent", "rectangle", 0.4, 9.6, [0.006, 0.2], "#cf2222", { pos: [-0.44, -0.24], anim: { in: ["stretchReveal", 0.5] } });
  b.text("Headline", "Headline", "We are opening\na new studio", 0.5, 9.5, { size: 0.085, weight: 800, color: "#18181b", align: "left", width: 0.42, pos: [-0.215, -0.24], reveal: ["line", "rise", 0.5, 0.2] });
  b.text("Date", "Date", "1 March 2027 · Lisbon", 1.4, 8.6, { size: 0.036, weight: 600, color: "#cf2222", align: "left", width: 0.42, pos: [-0.215, -0.07], anim: { in: ["fadeIn", 0.5] } });
  ["60 new positions", "Open to visitors every Friday", "Powered by local solar energy"].forEach((t, i) => b.text(`Fact ${i + 1}`, `Fact ${i + 1}`, `—  ${t}`, 2.4 + i * 0.9, 7.6 - i * 0.9, { size: 0.038, weight: 500, color: "#3f3f46", align: "left", width: 0.42, pos: [-0.215, 0.07 + i * 0.075], anim: { in: ["slideInLeft", 0.45, 0.3] } }));
  b.slot("Logo", "Your logo", 0.8, 9.2, { image: true, size: [600, 200], fit: "contain", scale: 0.16, pos: [-0.375, 0.38], anim: { in: ["fadeIn", 0.6] } });
});

template("Promotional advertisement", "Business", "A loud sale spot with a spinning star, big percentage and a deadline.", ["sale", "vertical", "shop"], [P, 30, "#ffd60a"], [["Upbeat", "Electronic"], ["happy", "energetic"], [115, 132]], 2.4, (b) => {
  b.solid("Base", "#ffd60a", 0, 8);
  b.shape("Star", "star", 0, 3.6, [0, 0.5], "#ef2f2f", { square: true, sides: 14, pos: [0, -0.08], anim: { in: ["rotateIn", 0.6], loop: ["rotationLoop", 12], out: ["shrinkOut", 0.3] } });
  b.text("Big", "Discount", "50%\nOFF", 0.3, 3.3, { font: "Anton", weight: 400, size: 0.3, lineHeight: 0.98, pos: [0, -0.08], anim: { in: ["popIn", 0.5], loop: ["wiggle", 1, 0.4], out: ["shrinkOut", 0.3] } });
  b.text("Strip", "Occasion", "WINTER SALE", 0, 8, { font: "Anton", weight: 400, size: 0.13, color: "#111114", pos: [0, -0.42], anim: { in: ["slideInTop", 0.4] } });
  list(3, (i) => {
    b.slot("Items", `Product ${i + 1}`, 3.6 + i * 1.1, i === 2 ? 2.2 : 1.1, { size: [1080, 1200], fit: "contain", scale: 0.86, pos: [0, -0.05], trans: i ? ["push", 0.25] : undefined, anim: i ? {} : { in: ["zoomIn", 0.3] } });
    b.text("Prices", `Price ${i + 1}`, ["$19", "$29", "$39"][i], 3.6 + i * 1.1, i === 2 ? 2.2 : 1.1, { font: "Anton", weight: 400, size: 0.17, background: "#ef2f2f", padding: 0.25, radius: 0.15, rotation: -6, pos: [0.2, 0.22], width: 0.5, anim: { in: ["popIn", 0.25] } });
  });
  b.text("Deadline", "Deadline", "Only until Sunday", 1, 7, { size: 0.075, weight: 800, background: "#111114", padding: 0.6, radius: 0.2, pos: [0, 0.38], anim: { in: ["slideInBottom", 0.4], loop: ["pulse", 1, 0.4] } });
});

template("Brand introduction", "Business", "Logo reveal with thin lines, one sentence about you and a light sweep.", ["logo", "minimal", "landscape"], [L, 30, "#111114"], [["Cinematic", "Technology", "Inspirational"], ["dramatic", "modern"]], 3.4, (b) => {
  b.solid("Base", "#111114", 0, 6);
  b.shape("Glow", "ellipse", 0, 6, [0, 1.1], "#3b1015", { square: true, fx: { gaussianBlur: { amount: 90 } }, anim: { in: ["fadeIn", 1.2], loop: ["breathing", 4] } });
  b.shape("Line above", "rectangle", 0.2, 5.8, [0.34, 0.003], "#ff5c5c", { pos: [0, -0.24], anim: { in: ["stretchReveal", 0.8] } });
  b.shape("Line below", "rectangle", 0.2, 5.8, [0.34, 0.003], "#ff5c5c", { pos: [0, 0.2], anim: { in: ["stretchReveal", 0.8] } });
  b.slot("Logo", "Your logo", 0.7, 5.3, { image: true, size: [1200, 600], fit: "contain", scale: 0.42, pos: [0, -0.02], anim: { in: ["blurReveal", 0.9] }, fx: { bloom: { amount: 0.4, radius: 20, threshold: 0.8 } } });
  b.text("Claim", "Claim", "Made with care since 1998", 1.8, 4.2, { size: 0.042, weight: 400, letterSpacing: 0.18, color: "#d4d4d8", pos: [0, 0.3], reveal: ["char", "fade", 0.4, 0.03] });
  b.adjust(0, 6, { fx: { lightLeaks: { amount: 0.35, speed: 1.2, hue: 8 } }, out: undefined });
});

// ---------------------------------------------------------------------------------------------------- Creator

template("YouTube introduction", "Creator", "Five seconds: two quick shots, channel name with a glitch, and out.", ["channel", "intro", "landscape"], [L, 60, "#000000"], [["Electronic", "Gaming"], ["energetic", "modern"], [120, 150]], 3, (b) => {
  b.slot("Shots", "Action shot 1", 0, 0.8, { keys: zoom(0.8, 1.2, 1) });
  b.slot("Shots", "Action shot 2", 0.8, 0.8, { keys: zoom(0.8, 1, 1.2), trans: ["whipPan", 0.2] });
  b.slot("Shots", "Background of the title", 1.6, 3.4, { keys: zoom(3.4, 1.1, 1.2), trans: ["glitchCut", 0.25], grade: { brightness: -0.35 }, fx: { gaussianBlur: { amount: 14 } }, out: ["fadeBlack", 0.4] });
  b.shape("Bar", "rectangle", 1.8, 3.2, [0.62, 0.26], "#ef2f2f", { rotation: -3, anim: { in: ["stretchReveal", 0.3], out: ["collapse", 0.3] } });
  b.text("Name", "Channel name", "CHANNEL NAME", 1.9, 3.1, { font: "Anton", weight: 400, size: 0.19, rotation: -3, anim: { in: ["zoomOutIn", 0.25], out: ["fadeOut", 0.2] }, fx: { glitch: { amount: 0.18, speed: 8, blocks: 20 } } });
  b.text("Topic", "Topic", "New video every Friday", 2.4, 2.4, { size: 0.045, weight: 700, color: "#111114", background: "#ffffff", padding: 0.4, radius: 0.1, pos: [0, 0.2], anim: { in: ["slideInBottom", 0.3], out: ["fadeOut", 0.2] } });
});

template("YouTube outro", "Creator", "End screen with free areas for two videos and a subscribe element, 20 seconds long.", ["end screen", "channel", "landscape"], [L, 30, "#18181b"], [["Lo-fi", "Upbeat"], ["relaxed", "positive"]], 4, (b) => {
  b.slot("Background", "Background, will be blurred", 0, 20, { fx: { gaussianBlur: { amount: 40 } }, grade: { brightness: -0.4 }, keys: zoom(20, 1.05, 1.25) });
  b.text("Thanks", "Thanks", "Thanks for watching!", 0.3, 19.7, { size: 0.085, weight: 800, pos: [0, -0.37], anim: { in: ["slideInTop", 0.5] } });
  [[-0.24, "Watch next"], [0.24, "You may also like"]].forEach(([x, t], i) => {
    b.shape(`Video ${i + 1}`, "rectangle", 0.6 + i * 0.2, 19.4 - i * 0.2, [0.4, 0.4], "#ffffff14", { stroke: "#ffffff", strokeWidth: 0.004, radius: 0.02, pos: [x, 0], anim: { in: ["zoomIn", 0.5] } });
    b.text(`Label ${i + 1}`, `Label ${i + 1}`, t, 0.9 + i * 0.2, 19.1 - i * 0.2, { size: 0.036, weight: 600, width: 0.4, pos: [x, -0.235], anim: { in: ["fadeIn", 0.5] } });
  });
  b.shape("Portrait ring", "ellipse", 1.1, 18.9, [0, 0.2], "#ef2f2f", { square: true, pos: [-0.12, 0.35], anim: { in: ["popIn", 0.4], loop: ["pulse", 2, 0.3] } });
  b.slot("Portrait", "Your picture", 1.1, 18.9, { image: true, size: [800, 800], fit: "contain", scale: 0.18, mask: { kind: "ellipse" }, pos: [-0.12, 0.35], anim: { in: ["popIn", 0.4] } });
  b.text("Subscribe", "Subscribe", "Subscribe", 1.4, 18.6, { size: 0.055, weight: 800, width: 0.3, background: "#ef2f2f", padding: 0.6, radius: 1, pos: [0.08, 0.35], anim: { in: ["popIn", 0.4], loop: ["heartbeat", 2, 0.5] } });
});

template("Podcast highlight", "Creator", "Guest video, animated sound bars, show name and karaoke captions for a strong quote.", ["podcast", "vertical", "captions"], [P, 30, "#151226"], [["Lo-fi", "Documentary"], ["thoughtful", "cool"]], 3.4, (b) => {
  b.shape("Backdrop", "rectangle", 0, 12, [1, 1], "#3b2a75", { fill2: "#151226", angle: 90 });
  b.slot("Guest", "Guest speaking", 0, 12, { size: [1080, 1080], fit: "contain", scale: 0.88, pos: [0, -0.1], mask: { kind: "rectangle", w: 1, h: 1, feather: 0 }, anim: { in: ["zoomIn", 0.5, 0.4] } });
  b.text("Show", "Show name", "THE LONG TABLE", 0.2, 11.8, { size: 0.055, weight: 800, letterSpacing: 0.16, pos: [0, -0.42], anim: { in: ["fadeIn", 0.5] } });
  b.text("Episode", "Episode", "Episode 48 · with Dana Fox", 0.4, 11.6, { size: 0.04, weight: 500, color: "#c4b5fd", pos: [0, -0.385], anim: { in: ["fadeIn", 0.5] } });
  list(11, (i) => b.shape(`Bar ${i + 1}`, "rectangle", 0.3, 11.7, [0.03, 0.055], "#a78bfa", { radius: 0.01, pos: [(i - 5) * 0.05, 0.4], keys: { scaleY: list(24, (k) => [k * 0.5, 0.25 + 0.75 * Math.abs(Math.sin(i * 1.7 + k * 2.3) * Math.cos(i * 0.6 - k * 1.1)), "easeInOut"]) } }));
  ["I thought I had failed.", "But failing was the point.", "That is where I learned to start."].forEach((t, i) => b.text("Quote", `Quote ${i + 1}`, t, 0.6 + i * 3.8, 3.7, { preset: "karaoke", size: 0.085, pos: [0, 0.27], highlightBackground: "#7c3aed" }));
});

template("Educational explainer", "Educational", "Question, three illustrated steps with a progress bar and a summary card.", ["learning", "steps", "landscape"], [L, 30, "#fdf6e3"], [["Corporate", "Acoustic", "Technology"], ["curious", "positive"]], 6.5, (b) => {
  b.solid("Paper", "#fdf6e3", 0, 20);
  b.text("Headline", "Question", "Why does bread rise?", 0.2, 3.3, { size: 0.12, weight: 800, color: "#1f2937", reveal: ["word", "pop", 0.35, 0.14], anim: { out: ["slideOutUp", 0.3] } });
  ["Yeast eats the sugar in the flour", "It gives off tiny bubbles of gas", "Gluten traps them, and the dough grows"].forEach((t, i) => {
    const at = 3.5 + i * 4.2;
    b.slot("Pictures", `Illustration ${i + 1}`, at, 4.2, { size: [1200, 900], fit: "contain", scale: 0.62, pos: [0.2, -0.05], ...(i ? { trans: ["slideUp", 0.5] } : { anim: { in: ["popIn", 0.5] } }) });
    b.text("Headline", `Step number ${i + 1}`, String(i + 1), at + 0.1, 3.9, { font: "Anton", weight: 400, size: 0.32, width: 0.2, color: ["#ef4444", "#0ea5e9", "#22c55e"][i], pos: [-0.38, -0.19], anim: { in: ["bounceIn", 0.6], out: ["fadeOut", 0.2] } });
    b.text("Steps", `Step ${i + 1}`, t, at + 0.3, 3.7, { size: 0.062, weight: 700, color: "#1f2937", align: "left", width: 0.34, pos: [-0.27, 0.12], anim: { in: ["fadeIn", 0.4], out: ["fadeOut", 0.2] } });
  });
  b.shape("Bar base", "rectangle", 3.5, 12.6, [0.9, 0.018], "#e7dcc0", { radius: 0.009, pos: [0, 0.44] });
  b.shape("Progress", "rectangle", 3.5, 12.6, [0.9, 0.018], "#f59e0b", { radius: 0.009, pos: [0, 0.44], keys: { cropR: [[0, 1, "linear"], [12.4, 0]] } });
  b.shape("Card", "rectangle", 16.1, 3.9, [0.76, 0.5], "#1f2937", { radius: 0.03, anim: { in: ["zoomIn", 0.4] } });
  b.text("Summary", "Summary", "Living yeast + time\n= light, airy bread", 16.3, 3.7, { size: 0.085, weight: 700, width: 0.7, reveal: ["line", "rise", 0.5, 0.4] });
});

template("Talking-head presentation", "Educational", "Speaker with name line, side points and a picture-in-picture for supporting material.", ["speaker", "lecture", "landscape"], [L, 30, "#0b0b0c"], [["Corporate", "Lo-fi"], ["professional", "relaxed"]], 7.5, (b) => {
  b.slot("Speaker", "You, speaking", 0, 18, { keys: { scale: [[0, 1], [5, 1], [5.6, 1.06], [16, 1.06], [16.6, 1]], x: [[0, 0], [5, 0], [5.6, -0.17], [16, -0.17], [16.6, 0]] }, out: ["fadeBlack", 0.6] });
  b.text("Lines", "Name", "Dr. Maya Lindqvist\nMarine biologist", 0.8, 3.8, { preset: "modernLowerThird" });
  b.shape("Side", "rectangle", 5, 11.4, [0.36, 1], "#0b0b0cd9", { pos: [0.32, 0], anim: { in: ["slideInRight", 0.6], out: ["slideOutRight", 0.5] } });
  b.text("Topic", "Topic", "Three things to know", 5.4, 10.6, { size: 0.05, weight: 800, align: "left", width: 0.3, pos: [0.32, -0.4], anim: { in: ["fadeIn", 0.4], out: ["fadeOut", 0.3] } });
  ["Corals are animals", "They build with sunlight", "Two degrees matter"].forEach((t, i) => b.text(`Point ${i + 1}`, `Point ${i + 1}`, `${i + 1}.  ${t}`, 6 + i * 3, 10 - i * 3, { size: 0.04, weight: 500, align: "left", width: 0.3, pos: [0.32, 0.14 + i * 0.1], anim: { in: ["slideInRight", 0.4, 0.3], out: ["fadeOut", 0.3] } }));
  b.slot("Support", "Supporting picture or clip", 6, 10, { fit: "contain", scale: 0.3, pos: [0.32, -0.15], anim: { in: ["popIn", 0.4], out: ["fadeOut", 0.3] } });
});

// ---------------------------------------------------------------------------------------------------- Cinematic

const letterbox = (b, d) => [-0.44, 0.44].forEach((y, i) => b.shape(i ? "Bar below" : "Bar above", "rectangle", 0, d, [1.01, 0.122], "#000000", { pos: [0, y], anim: { in: [i ? "slideInBottom" : "slideInTop", 1] } }));

template("Cinematic travel montage", "Cinematic", "Wide frame, warm light, place names and slow transitions between seven locations.", ["travel", "widescreen", "landscape"], [L, 24, "#000000"], [["Travel", "Cinematic", "Inspirational"], ["adventurous", "hopeful"]], 1.8, (b) => {
  const places = ["Azores", "Chapada", "Lofoten", "Kyoto", "Atacama", "Dolomites", "Home"];
  places.forEach((p, i) => {
    b.slot("Places", `Location ${i + 1}`, i * 3, 3, { filter: "tealOrange", keys: i % 2 ? { scale: [[0, 1.14, "linear"], [3, 1.02]] } : { x: [[0, -0.03, "linear"], [3, 0.03]], scale: [[0, 1.08], [3, 1.08]] }, trans: i ? [["crossDissolve", 0.9], ["lightLeakCut", 0.8], ["directionalBlur", 0.5]][i % 3] : ["fadeBlack", 1], out: i === 6 ? ["fadeBlack", 1.2] : undefined });
    b.text("Names", `Name ${i + 1}`, p, i * 3 + 0.6, 2, { size: 0.036, weight: 500, letterSpacing: 0.5, uppercase: true, pos: [0, 0.28], anim: { in: ["fadeIn", 0.5], out: ["fadeOut", 0.4] }, shadow: 0.3 });
  });
  b.text("Title", "Title", "FARTHER", 0.8, 2.1, { preset: "cinematicTitle", size: 0.17, letterSpacing: 0.4 });
  letterbox(b, 21);
  b.adjust(0, 21, { fx: { grain: { amount: 0.12 }, bloom: { amount: 0.35, radius: 30, threshold: 0.75 } } });
});

template("Documentary introduction", "Cinematic", "Archive pictures, facts typed on screen and a calm serif title.", ["documentary", "archive", "landscape"], [L, 24, "#0d0c0a"], [["Documentary", "Suspense"], ["serious", "thoughtful"]], 12.5, (b) => {
  const facts = ["In 1931, the river moved.", "Nobody wrote down why.", "Until these pictures were found."];
  facts.forEach((t, i) => {
    b.slot("Archive", `Archive picture ${i + 1}`, i * 3.6, 3.6, { image: true, filter: "documentary", grade: { saturation: -0.6 }, keys: { scale: [[0, 1.05 + i * 0.02, "linear"], [3.6, 1.18]], y: [[0, i % 2 ? 0.03 : -0.03, "linear"], [3.6, 0]] }, trans: i ? ["fadeBlack", 0.9] : ["fadeBlack", 1.2], out: i === 2 ? ["fadeBlack", 0.8] : undefined });
    b.text("Facts", `Fact ${i + 1}`, t, i * 3.6 + 0.8, 2.6, { font: "JetBrains Mono", size: 0.042, weight: 500, align: "left", width: 0.6, pos: [-0.14, 0.34], reveal: ["char", "type", 0.01, 0.045], anim: { out: ["fadeOut", 0.3] }, shadow: 0.4 });
  });
  b.text("Facts", "Title", "The River\nThat Left", 11, 4, { preset: "documentaryTitle", size: 0.16, pos: [0, -0.02], anim: { in: ["blurReveal", 1.4], out: ["fadeOut", 0.8] } });
  b.text("Credit", "Credit", "a film by Noor Hassan", 12.2, 2.8, { size: 0.034, weight: 400, letterSpacing: 0.2, color: "#c9bfae", pos: [0, 0.22], anim: { in: ["fadeIn", 0.8], out: ["fadeOut", 0.8] } });
  b.adjust(0, 15, { fx: { filmScratches: { amount: 0.35, density: 4 }, grain: { amount: 0.28 }, vignette: { amount: 0.6 } } });
});

template("Nature showcase", "Cinematic", "Quiet, green and slow, with species labels and a wide closing shot.", ["nature", "calm", "landscape"], [L, 30, "#06120c"], [["Ambient", "Relaxing", "Documentary"], ["peaceful", "calm"]], 6, (b) => {
  [["European robin", "Erithacus rubecula"], ["Common fern", "Dryopteris filix-mas"], ["Red deer", "Cervus elaphus"]].forEach(([n, l], i) => {
    const at = i * 5;
    b.slot("Nature", `Nature shot ${i + 1}`, at, 5, { filter: "nature", keys: zoom(5, 1, 1.08), trans: i ? ["crossDissolve", 1.4] : ["fadeBlack", 1.2] });
    b.shape("Lines", "rectangle", at + 1, 3.3, [0.002, 0.11], "#b7e4c7", { pos: [-0.44, 0.35], anim: { in: ["stretchReveal", 0.6], out: ["fadeOut", 0.4] } });
    b.text("Labels", `Name ${i + 1}`, n, at + 1.1, 3.2, { size: 0.05, weight: 600, align: "left", width: 0.4, pos: [-0.225, 0.325], anim: { in: ["fadeIn", 0.6], out: ["fadeOut", 0.4] }, shadow: 0.3 });
    b.text("Latin", `Detail ${i + 1}`, l, at + 1.3, 3, { font: "Playfair Display", italic: true, size: 0.036, weight: 400, color: "#d8f3dc", align: "left", width: 0.4, pos: [-0.225, 0.385], anim: { in: ["fadeIn", 0.6], out: ["fadeOut", 0.4] }, shadow: 0.3 });
  });
  b.slot("Nature", "Wide landscape", 15, 6, { filter: "nature", keys: { scale: [[0, 1.2, "linear"], [6, 1.02]] }, trans: ["crossDissolve", 1.6], out: ["fadeBlack", 1.5] });
  b.text("Labels", "Closing line", "Leave only footprints", 16.5, 3.8, { font: "Playfair Display", italic: true, size: 0.09, weight: 500, reveal: ["word", "blur", 0.8, 0.3], anim: { out: ["fadeOut", 0.8] }, shadow: 0.3 });
});

template("Cinematic opening titles", "Cinematic", "Opening credits for a film: names over dark pictures and a slow main title.", ["credits", "film", "widescreen"], [L, 24, "#000000"], [["Cinematic", "Suspense"], ["dark", "epic"]], 14, (b) => {
  [["a film by", "ELIAS NORD"], ["starring", "IDA BERG"], ["music by", "TOMAS VALE"]].forEach(([r, n], i) => {
    const at = i * 4, x = i % 2 ? 0.2 : -0.2;
    b.slot("Scenes", `Scene ${i + 1}`, at, 4, { filter: "cinematicCool", grade: { brightness: -0.12 }, keys: zoom(4, 1.02, 1.12), trans: i ? ["fadeBlack", 1.4] : ["fadeBlack", 1.6] });
    b.text("Roles", `Role ${i + 1}`, r, at + 1, 2.3, { font: "Playfair Display", italic: true, size: 0.034, weight: 400, color: "#d6d3d1", width: 0.4, pos: [x, -0.035], anim: { in: ["fadeIn", 0.8], out: ["fadeOut", 0.6] } });
    b.text("People", `Person ${i + 1}`, n, at + 1.2, 2.1, { size: 0.05, weight: 400, letterSpacing: 0.35, width: 0.4, pos: [x, 0.025], anim: { in: ["blurReveal", 0.9], out: ["fadeOut", 0.6] } });
  });
  b.slot("Scenes", "Title scene", 12, 6, { filter: "cinematicCool", grade: { brightness: -0.2 }, keys: zoom(6, 1.15, 1), trans: ["fadeBlack", 1.4], out: ["fadeBlack", 1.4] });
  b.text("People", "Film title", "NORTHLIGHT", 12.9, 4.2, { font: "Oswald", weight: 300, size: 0.16, letterSpacing: 0.45, width: 1, reveal: ["char", "blur", 1, 0.12], anim: { loop: ["subtleZoom", 5, 0.6], out: ["fadeOut", 0.9] } });
  letterbox(b, 18);
  b.adjust(0, 18, { fx: { grain: { amount: 0.2 }, vignette: { amount: 0.5 } } });
});

template("Adventure montage", "Cinematic", "Speed ramps, map-style labels and shaking action shots, ending on a summit.", ["outdoor", "action", "landscape"], [L, 60, "#101418"], [["Rock", "Cinematic", "Travel"], ["bold", "adventurous"], [110, 150]], 1.5, (b) => {
  const ramp = [{ at: 0, speed: 2.2 }, { at: 0.35, speed: 0.6 }, { at: 0.7, speed: 0.6 }, { at: 1, speed: 2.4 }];
  list(5, (i) => b.slot("Action", `Action ${i + 1}`, i * 2.2, 2.2, { ramp, filter: "highContrast", trans: i ? [["whipPan", 0.3], ["spin", 0.4], ["zoomInCut", 0.35], ["filmBurn", 0.5]][i - 1] : undefined, fx: { cameraShake: { amount: i % 2 ? 9 : 4, speed: 8, rotation: 0.4 } }, scale: 1.05 }));
  b.slot("Action", "The summit", 11, 4.5, { filter: "goldenHour", keys: { scale: [[0, 1.3, "easeOut"], [4.5, 1]] }, trans: ["fadeWhite", 0.5], out: ["fadeBlack", 0.8] });
  b.text("Data", "Coordinates", "46.5372° N\n7.9626° E", 0.3, 5, { font: "JetBrains Mono", size: 0.032, weight: 500, align: "left", width: 0.3, color: "#fbbf24", pos: [-0.32, -0.4], reveal: ["char", "type", 0.01, 0.03], anim: { out: ["fadeOut", 0.3] } });
  b.text("Words", "Title", "BEYOND\nTHE RIDGE", 0.4, 3, { font: "Oswald", size: 0.17, weight: 700, lineHeight: 1.02, align: "left", width: 0.7, pos: [-0.12, 0.2], anim: { in: ["slideInLeft", 0.35], out: ["slideOutLeft", 0.3] }, shadow: 0.2 });
  b.text("Words", "Altitude", "4,158 m", 11.8, 3, { font: "Oswald", weight: 700, size: 0.2, anim: { in: ["maskReveal", 0.7], out: ["fadeOut", 0.5] }, shadow: 0.25 });
});

// ---------------------------------------------------------------------------------------------------- Creative

template("Retro VHS montage", "Creative", "Home video from another decade: tape noise, date stamp and a play symbol.", ["retro", "tape", "4:3"], [[1440, 1080], 30, "#000000"], [["Gaming", "Lo-fi", "Electronic"], ["retro", "nostalgic"]], 1.4, (b) => {
  list(5, (i) => b.slot("Tape", `Home video ${i + 1}`, i * 2.6, 2.6, { filter: "retro", trans: i ? ["glitchCut", 0.4, { amount: 0.5 }] : undefined, scale: 1.04 }));
  b.text("Play", "Status", "PLAY ►", 0, 13, { font: "JetBrains Mono", weight: 700, size: 0.06, align: "left", width: 0.4, pos: [-0.24, -0.4], keys: { opacity: list(14, (i) => [i, i % 2 ? 0.15 : 1, "step"]).slice(0, 13) } });
  b.text("Stamp", "Date stamp", "AUG 14 1994\nPM 6:42", 0, 13, { font: "JetBrains Mono", weight: 700, size: 0.055, align: "left", width: 0.45, pos: [-0.215, 0.37] });
  b.text("Title", "Title", "Summer Tape", 0.4, 2.1, { preset: "retroType", size: 0.19 });
  b.adjust(0, 13, { fx: { vhs: { amount: 0.55, noise: 0.35, tracking: 0.45 }, scanlines: { amount: 0.35, count: 270, speed: 1, curve: 0.25 }, vignette: { amount: 0.5 } } });
});

template("Minimal photo story", "Lifestyle", "White space, one photo at a time and short sentences.", ["minimal", "photos", "4:5"], [F, 30, "#fafaf9"], [["Ambient", "Acoustic", "Relaxing"], ["calm", "reflective"]], 1.6, (b) => {
  b.solid("Paper", "#fafaf9", 0, 14);
  ["It was raining when we met.", "You brought two umbrellas.", "We used neither.", "Seven years today."].forEach((t, i) => {
    const at = i * 3.5, wide = i % 2;
    b.slot("Photos", `Photo ${i + 1}`, at, 3.5, { image: true, size: wide ? [1350, 900] : [900, 1100], fit: "contain", scale: wide ? 0.86 : 0.7, pos: [0, -0.08], anim: { in: ["fadeIn", 0.8], out: ["fadeOut", 0.5] } });
    b.text("Sentences", `Sentence ${i + 1}`, t, at + 0.6, 2.7, { font: "Playfair Display", size: 0.052, weight: 400, color: "#292524", pos: [0, 0.4], reveal: ["word", "fade", 0.6, 0.12], anim: { out: ["fadeOut", 0.4] } });
  });
});

template("Animated typography", "Creative", "Words only: six kinetic scenes with changing colors, sizes and rhythms.", ["kinetic", "text", "square"], [S, 30, "#111114"], [["Electronic", "Hip-hop", "Upbeat"], ["bright", "driving"], [100, 128]], 3.5, (b) => {
  const pal = [["#111114", "#ffffff"], ["#ef2f2f", "#ffffff"], ["#f5f5f4", "#111114"], ["#2563eb", "#fef08a"], ["#fef08a", "#111114"], ["#111114", "#ff5c5c"]];
  const words = ["WORDS", "CAN\nJUMP", "slide", "g r o w", "SHAKE", "and stop."];
  const how = [
    { size: 0.2, weight: 900, reveal: ["char", "pop", 0.25, 0.06] }, { font: "Anton", weight: 400, size: 0.36, lineHeight: 1, anim: { in: ["bounceIn", 0.6], loop: ["bounceLoop", 0.8] } }, { font: "Playfair Display", italic: true, size: 0.3, weight: 600, anim: { in: ["slideInRight", 0.4], out: ["slideOutLeft", 0.35] } },
    { size: 0.16, weight: 300, keys: { scale: [[0, 0.4, "easeOut"], [1.4, 1.35]] } }, { font: "Anton", weight: 400, size: 0.34, anim: { in: ["zoomOutIn", 0.2], loop: ["shake", 0.4, 0.8] } }, { size: 0.15, weight: 700, reveal: ["char", "type", 0.01, 0.07] },
  ];
  words.forEach((w, i) => {
    b.solid("Colors", pal[i][0], i * 1.5, 1.5, { trans: i ? [["wipeHorizontal", 0.3], ["circleReveal", 0.35], ["slideUp", 0.3], ["wipeRadial", 0.35], ["maskShapes", 0.35]][i - 1] : undefined });
    b.text("Words", `Word ${i + 1}`, w, i * 1.5 + (i ? 0.1 : 0), 1.4, { color: pal[i][1], ...how[i] });
  });
});

template("Beat-synchronized montage", "Creative", "Sixteen cuts on a 120 BPM grid with a flash on every bar. “Cut to the beat” fits it to your song.", ["music", "vertical", "beats"], [P, 30, "#000000"], [["Electronic", "Fitness and motivation", "Hip-hop"], ["energetic", "driving"], [118, 122]], 8.7, (b) => {
  const lens = [1, 1, 0.5, 0.5, 1, 1, 1, 0.5, 0.5, 1, 0.5, 0.5, 0.5, 0.5, 1, 1];
  lens.reduce((at, d, i) => {
    b.slot("Beats", `Beat ${i + 1}`, at, d, { keys: { scale: [[0, 1.18, "easeOut"], [Math.min(0.35, d - 0.05), 1.02]] }, filter: i % 4 === 3 ? "nightlife" : undefined });
    if (at % 2 === 0) b.solid("Flash", "#ffffff", at, 0.2, { blend: "screen", keys: { opacity: [[0, 0.75, "easeOut"], [0.17, 0]] } });
    return at + d;
  }, 0);
  b.text("Words", "Title", "DROP IT", 8, 2, { font: "Anton", weight: 400, size: 0.26, anim: { in: ["zoomOutIn", 0.2], loop: ["pulse", 0.5, 0.8] }, fx: { chromaticAberration: { amount: 10, radial: 0, angle: 0 } } });
});

template("Modern portfolio showcase", "Creative", "Name, four projects in tilted frames with captions, and your contact.", ["portfolio", "design", "landscape"], [L, 30, "#e8e6e1"], [["Technology", "Lo-fi", "Corporate"], ["modern", "cool"]], 4.6, (b) => {
  b.solid("Paper", "#e8e6e1", 0, 17.5);
  b.text("Headline", "Name", "Mika Sato", 0.2, 3, { size: 0.18, weight: 800, color: "#1c1917", align: "left", width: 0.8, pos: [-0.04, -0.05], reveal: ["char", "slide", 0.4, 0.03], anim: { out: ["slideOutUp", 0.35] } });
  b.text("Small", "Profession", "Selected work, 2024 – 2026", 0.8, 2.4, { size: 0.042, weight: 500, color: "#78716c", align: "left", width: 0.8, pos: [-0.035, 0.09], anim: { in: ["fadeIn", 0.5], out: ["fadeOut", 0.3] } });
  [["Harbor", "Brand identity"], ["Quiet Type", "Typeface"], ["Lumen", "Mobile app"], ["Folio 9", "Magazine"]].forEach(([n, k], i) => {
    const at = 3.2 + i * 2.8, c = ["#ef4444", "#2563eb", "#16a34a", "#a855f7"][i];
    b.shape("Frames", "rectangle", at, 2.8, [0.56, 0.74], c, { radius: 0.02, pos: [0.17, 0], rotation: i % 2 ? 4 : -4, anim: { in: ["slideInRight", 0.45], out: ["slideOutUp", 0.35] } });
    b.slot("Work", `Project ${i + 1}`, at + 0.1, 2.7, { size: [1600, 1200], fit: "contain", scale: 0.68, pos: [0.17, 0], anim: { in: ["slideInRight", 0.5], out: ["slideOutUp", 0.35] } });
    b.text("Headline", `Title ${i + 1}`, n, at + 0.2, 2.5, { size: 0.08, weight: 800, color: "#1c1917", align: "left", width: 0.32, pos: [-0.3, -0.05], anim: { in: ["maskReveal", 0.4], out: ["fadeOut", 0.2] } });
    b.text("Small", `Kind ${i + 1}`, k, at + 0.3, 2.4, { size: 0.036, weight: 500, color: c, align: "left", width: 0.32, pos: [-0.3, 0.05], anim: { in: ["fadeIn", 0.4], out: ["fadeOut", 0.2] } });
  });
  b.text("Headline", "Contact", "Let’s make something", 14.5, 3, { size: 0.12, weight: 800, color: "#1c1917", width: 0.9, reveal: ["word", "rise", 0.4, 0.12] });
  b.text("Small", "Address", "hello@mika.example", 15.1, 2.4, { size: 0.045, weight: 600, color: "#ffffff", background: "#1c1917", padding: 0.6, radius: 1, pos: [0, 0.15], anim: { in: ["popIn", 0.4] } });
});

if (all.length !== 30 || new Set(all.map((t) => t.id)).size !== 30) throw new Error(`${all.length} templates`);
writeFileSync(new URL("templates/builtin.json", root), "[\n" + all.map((t) => JSON.stringify(t)).join(",\n") + "\n]\n");
console.log(`${all.length} templates, ${all.reduce((n, t) => n + t.project.media.length, 0)} slots`);
