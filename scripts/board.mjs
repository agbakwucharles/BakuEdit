/** Helpers to write projects by hand, for the built-in templates and for the footage of the end-to-end test */
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";

const root = new URL("..", import.meta.url);
const TEXTS = JSON.parse(readFileSync(new URL("presets/text.json", root)));
export const SEC = 705_600_000;
export const id = (...s) => createHash("sha256").update(s.join("/")).digest("hex").slice(0, 16);
const T = { x: 0, y: 0, scale: 1, scaleX: 1, scaleY: 1, rotation: 0, anchorX: 0.5, anchorY: 0.5, opacity: 1, flipH: false, flipV: false, cropL: 0, cropT: 0, cropR: 0, cropB: 0, fit: "contain" };
export const A = { volume: 1, gainDb: 0, pan: 0, muted: false, fadeIn: 0, fadeOut: 0, pitch: 0, eq: [0, 0, 0, 0], denoise: 0, compress: 0, limit: false, voice: false };
const TEXT = { content: "", font: "Inter", weight: 700, italic: false, size: 0.08, color: "#ffffff", gradientAngle: 90, outlineColor: "#000000", outline: 0, shadowColor: "#000000b0", shadow: 0, shadowX: 0, shadowY: 0.05, padding: 0.35, radius: 0.15, accentSide: "left", letterSpacing: 0, lineHeight: 1.2, align: "center", valign: "middle", width: 0.8, uppercase: false };
const SHAPE = { kind: "rectangle", w: 0.3, h: 0.3, fill: "#ef2f2f", angle: 90, strokeWidth: 0.01, radius: 0, sides: 5 };
const ANIM = new Map(JSON.parse(readFileSync(new URL("presets/animations.json", root))).map((a) => [a.id, a]));

/** Builds the timeline of a project with short calls. Times are seconds, positions are shares of the canvas. */
export class Board {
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
      c.animations[slot] = { preset, duration: Math.min(c.duration, this.t(sec ?? ANIM.get(preset).duration / (ANIM.get(preset).duration > 1000 ? SEC : 1))), intensity, direction: 0, repeat };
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
