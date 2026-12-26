/**
 * Every edit is a pure function from a project to a new project. Unchanged parts are shared between the two, which makes
 * the history cheap. An edit that is not possible returns the same project.
 */
import { produce } from "immer";
import { consumed, rampSlice, sourceTime } from "@/animations/evaluate";
import { clamp, uid } from "@/lib/utils";
import { SECOND, frame, frameToTicks, snapToFrame, ticksToFrame } from "@/lib/time";
import { AUDIO, SHAPE, TEXT, TRANSFORM, type Clip, type ClipKind, type Marker, type Media, type Project, type Sequence, type TextStyle, type Ticks, type Track, type TrackKind, type Transition } from "@/types/project";

export const end = (c: Pick<Clip, "start" | "duration">) => c.start + c.duration;
export const sequence = (p: Project, id: string): Sequence => {
  const s = p.sequences.find((q) => q.id === id) ?? p.sequences.find((q) => q.id === p.root);
  if (!s) throw new Error("The project has no main sequence.");
  return s;
};
export const lengthOf = (s: Sequence): Ticks => s.tracks.reduce((m, t) => t.clips.reduce((n, c) => Math.max(n, end(c)), m), 0);
export function findClip(s: Sequence, id: string): { clip: Clip; track: Track; index: number } | undefined {
  for (const track of s.tracks) {
    const index = track.clips.findIndex((c) => c.id === id);
    if (index >= 0) return { clip: track.clips[index]!, track, index };
  }
  return undefined;
}
export const clipsOf = (s: Sequence, ids: Iterable<string>): Clip[] => {
  const want = new Set(ids);
  return s.tracks.flatMap((t) => t.clips.filter((c) => want.has(c.id)));
};
export const mediaOf = (p: Project, c: Clip): Media | undefined => (c.media ? p.media.find((m) => m.id === c.media) : undefined);

const edit = (p: Project, seq: string, f: (s: Sequence, d: Project) => void): Project =>
  produce(p, (d) => {
    f(sequence(d, seq), d);
    for (const t of sequence(d, seq).tracks) t.clips.sort((a, b) => a.start - b.start);
  });

// Making things

export function newTrack(kind: TrackKind, name: string): Track {
  return { id: uid(), kind, name, locked: false, muted: false, solo: false, hidden: false, height: kind === "audio" ? 48 : kind === "text" || kind === "caption" || kind === "adjustment" ? 34 : 60, volume: 1, pan: 0, clips: [] };
}
export function newClip(kind: ClipKind, name: string, duration: Ticks, more: Partial<Clip> = {}): Clip {
  return { id: uid(), name, kind, start: 0, duration, disabled: false, sourceIn: 0, speed: 1, reversed: false, freeze: false, preservePitch: true, transform: { ...TRANSFORM }, blend: "normal", animations: {}, audio: { ...AUDIO, eq: [0, 0, 0, 0] }, ...more };
}
export function newProject(name: string, settings: Partial<Project["settings"]> = {}): Project {
  const root = uid();
  const now = new Date().toISOString();
  return {
    format: "bakuedit", version: 1, id: uid(), name, createdAt: now, modifiedAt: now,
    settings: { width: 1920, height: 1080, fps: { num: 30, den: 1 }, background: "#000000", masterVolume: 1, limiter: true, ...settings },
    media: [], sequences: [{ id: root, name: "Main", tracks: [newTrack("audio", "Audio 1"), newTrack("video", "Video 1")] }], root,
  };
}
/** Still pictures and other endless sources get this length. */
export const STILL = 5 * SECOND;
export const isEndless = (m: Media | undefined) => !m || m.kind === "image" || m.kind === "svg";
export function clipFromMedia(p: Project, m: Media): Clip {
  const d = isEndless(m) ? STILL : m.duration || STILL;
  return newClip("media", m.name.replace(/\.[^.]+$/, ""), Math.max(frame(p.settings.fps), snapDown(p, d)), { media: m.id });
}
const snapUp = (p: Project, t: number) => frameToTicks(p.settings.fps, ticksToFrame(p.settings.fps, Math.ceil(t) - 1) + 1);
/** The way from `base` that comes closest to `by`, ends on a frame and stays between `low` and `high`. 0 if there is none. */
function within(p: Project, base: Ticks, by: Ticks, low: number, high: number): Ticks {
  const first = snapUp(p, Math.max(0, base + low)) - base;
  const last = Number.isFinite(high) ? snapDown(p, base + high + 1) - base : Infinity;
  return first > last ? 0 : clamp(snapToFrame(p.settings.fps, Math.max(0, base + clamp(by, low, high))) - base, first, last);
}
const snapDown = (p: Project, t: Ticks) => frameToTicks(p.settings.fps, ticksToFrame(p.settings.fps, t));
export const textClip = (t: Partial<TextStyle>, d: Ticks, more: Partial<Clip> = {}) => newClip("text", (t.content ?? "Text").split("\n")[0]!.slice(0, 40), d, { text: { ...TEXT, ...t }, ...more });
/** Captions of a tall video are larger and higher, where the buttons of social networks do not cover them. */
export const captionStyle = (content: string, tall: boolean, words: Ticks[] = []): TextStyle => ({ ...TEXT, content, size: tall ? 0.034 : 0.05, weight: 700, width: tall ? 0.86 : 0.7, outline: 0.07, ...(words.length ? { words } : {}) });
export const shapeClip = (s: Partial<typeof SHAPE>, d: Ticks) => newClip("shape", s.kind ?? "Shape", d, { shape: { ...SHAPE, ...s } });

export const trackKindFor = (c: Clip, m?: Media): TrackKind =>
  c.kind === "text" ? "text" : c.kind === "caption" ? "caption" : c.kind === "adjustment" ? "adjustment" : c.kind === "shape" ? "overlay" : c.kind === "media" && m && !m.hasVideo ? "audio" : "video";
/** Pictures may lie on every picture track, but sound needs an audio track, and captions stay together. */
export function fits(t: Track, c: Clip, m?: Media): boolean {
  const k = trackKindFor(c, m);
  if (k === "audio" || t.kind === "audio") return k === t.kind;
  if (k === "caption" || t.kind === "caption") return k === t.kind;
  if (k === "adjustment" || t.kind === "adjustment") return k === t.kind;
  return true;
}
export const isFree = (t: Track, start: Ticks, stop: Ticks, except?: Set<string>) => !t.clips.some((c) => !except?.has(c.id) && c.start < stop && end(c) > start);

const NAMES: Record<TrackKind, string> = { video: "Video", audio: "Audio", text: "Text", caption: "Captions", overlay: "Overlay", adjustment: "Adjustment" };
export const trackName = (s: Sequence, k: TrackKind) => {
  let n = 1;
  while (s.tracks.some((t) => t.name === `${NAMES[k]} ${n}`)) n++;
  return `${NAMES[k]} ${n}`;
};
/** Adds a track where it belongs: sound below the pictures, captions on top. */
function placeTrack(s: Sequence, k: TrackKind, above?: number): Track {
  const t = newTrack(k, trackName(s, k));
  if (k === "audio") {
    // Tracks are stored bottom first, and audio tracks grow downwards.
    s.tracks.unshift(t);
    return s.tracks[0]!;
  }
  const captions = s.tracks.findIndex((x) => x.kind === "caption");
  const at = k === "caption" || captions < 0 ? s.tracks.length : captions;
  const i = above === undefined ? at : Math.min(above + 1, at);
  s.tracks.splice(i, 0, t);
  return s.tracks[i]!;
}

/** Puts a clip on the wanted track, or on another one that has room, or on a new one. */
export function add(p: Project, seq: string, clips: Clip[], at: Ticks, wanted?: string): { project: Project; ids: string[] } {
  const ids: string[] = [];
  const project = edit(p, seq, (s, d) => {
    let t = snapToFrame(d.settings.fps, Math.max(0, at));
    for (const raw of clips) {
      const c: Clip = { ...raw, start: t };
      const m = mediaOf(d, c);
      const room = (x: Track) => !x.locked && fits(x, c, m) && isFree(x, c.start, end(c));
      const kind = trackKindFor(c, m);
      const first = s.tracks.find((x) => x.id === wanted);
      const target = (first && room(first) ? first : undefined) ?? (first ? undefined : s.tracks.filter((x) => x.kind === kind).find(room)) ?? placeTrack(s, kind, first && first.kind !== "audio" ? s.tracks.indexOf(first) : undefined);
      target.clips.push(c);
      ids.push(c.id);
      t = end(c);
    }
  });
  return { project, ids };
}
/** Pushes everything behind `at` aside and puts the clips there. */
export function insert(p: Project, seq: string, clips: Clip[], at: Ticks, wanted?: string): { project: Project; ids: string[] } {
  const t = snapToFrame(p.settings.fps, Math.max(0, at));
  const total = clips.reduce((n, c) => n + c.duration, 0);
  const cut = split(p, seq, undefined, t);
  const moved = edit(cut, seq, (s) => {
    for (const x of s.tracks) if (!x.locked) for (const c of x.clips) if (c.start >= t) c.start += total;
    for (const m of s.markers ?? []) if (m.time >= t) m.time += total;
  });
  return add(moved, seq, clips, t, wanted);
}

// Selection

/** Adds the group and the other half of picture and sound. */
export function partners(s: Sequence, ids: Iterable<string>): Set<string> {
  const out = new Set(ids);
  const all = s.tracks.flatMap((t) => t.clips);
  const mine = all.filter((c) => out.has(c.id));
  const groups = new Set(mine.map((c) => c.group).filter(Boolean));
  for (const c of all) if (c.group && groups.has(c.group)) out.add(c.id);
  const links = new Set(all.filter((c) => out.has(c.id)).map((c) => c.link).filter(Boolean));
  for (const c of all) if (c.link && links.has(c.link)) out.add(c.id);
  return out;
}
const unlocked = (s: Sequence, ids: Set<string>) => new Set(s.tracks.filter((t) => !t.locked).flatMap((t) => t.clips.filter((c) => ids.has(c.id)).map((c) => c.id)));

// Moving

/** Moves clips by time and by tracks. If they do not fit there, they go where they fit. */
export function move(p: Project, seq: string, ids: Iterable<string>, by: Ticks, lanes = 0): Project {
  const s0 = sequence(p, seq);
  const mine = unlocked(s0, new Set(ids));
  const clips = clipsOf(s0, mine);
  if (!clips.length) return p;
  const first = Math.min(...clips.map((c) => c.start));
  const dt = snapToFrame(p.settings.fps, Math.max(0, first + by)) - first;
  if (!dt && !lanes) return p;
  return edit(p, seq, (s, d) => {
    const taken: { c: Clip; lane: number }[] = [];
    s.tracks.forEach((t, lane) => {
      for (const c of t.clips) if (mine.has(c.id)) taken.push({ c: { ...c, start: c.start + dt }, lane });
      t.clips = t.clips.filter((c) => !mine.has(c.id));
    });
    const before = s.tracks.map((t) => t.id);
    for (const { c, lane } of taken) {
      const m = mediaOf(d, c);
      const own = s.tracks.find((t) => t.id === before[lane])!;
      const wanted = s.tracks.find((t) => t.id === before[lane + lanes]) ?? (lanes ? undefined : own);
      const room = (t: Track | undefined) => t && !t.locked && fits(t, c, m) && isFree(t, c.start, end(c));
      const target = room(wanted) ? wanted : lanes && wanted && !fits(wanted, c, m) && room(own) ? own : undefined;
      (target ?? s.tracks.find((t) => t.kind === own.kind && t.id !== own.id && room(t)) ?? placeTrack(s, trackKindFor(c, m), wanted && wanted.kind !== "audio" ? s.tracks.indexOf(wanted) : undefined)).clips.push(c);
    }
  });
}

// Trimming

/** How far the edge of a clip can move before its source ends. Negative values lengthen the start. */
function sourceRoom(p: Project, c: Clip, edge: "start" | "end"): number {
  const m = mediaOf(p, c);
  const total = c.kind === "sequence" ? lengthOf(sequence(p, c.sequence ?? "")) : c.kind === "media" && !isEndless(m) ? (m?.duration ?? 0) : 0;
  if (!total || c.freeze) return Infinity;
  const used = consumed(c, c.duration);
  const behind = total - c.sourceIn - used;
  const free = (edge === "start") === c.reversed ? behind : c.sourceIn;
  const r = c.ramp;
  const speed = c.speed * (r?.length ? (edge === "start" ? r[0]!.speed : r[r.length - 1]!.speed) : 1);
  return Math.max(0, free / speed);
}
function cutStart(c: Clip, by: Ticks): void {
  if (!c.reversed && !c.freeze) c.sourceIn = Math.max(0, c.sourceIn + consumed(c, by));
  c.ramp = rampSlice(c.ramp, by / c.duration, 1);
  if (!c.ramp) delete c.ramp;
  c.start += by;
  c.duration -= by;
  shiftInside(c, -by);
}
function cutEnd(c: Clip, by: Ticks): void {
  const d = c.duration - by;
  if (c.reversed && !c.freeze) c.sourceIn = Math.max(0, c.sourceIn + consumed(c, c.duration) - consumed(c, d));
  c.ramp = rampSlice(c.ramp, 0, d / c.duration);
  if (!c.ramp) delete c.ramp;
  c.duration = d;
}
/** Keyframes and word times stay where they are in the source. */
function shiftInside(c: Clip, by: Ticks): void {
  for (const k of Object.values(c.keyframes ?? {})) for (const x of k) x.t += by;
  if (c.text?.words) c.text.words = c.text.words.map((w) => w + by);
}

/** Moves one edge. With `ripple`, everything behind follows. */
export function trim(p: Project, seq: string, id: string, edge: "start" | "end", by: Ticks, ripple = false): Project {
  const s0 = sequence(p, seq);
  const f0 = findClip(s0, id);
  if (!f0 || f0.track.locked) return p;
  const one = frame(p.settings.fps);
  const twins = clipsOf(s0, partnersByLink(s0, id)).filter((c) => c.start === f0.clip.start && c.duration === f0.clip.duration && !findClip(s0, c.id)!.track.locked);
  let low = -Infinity;
  let high = Infinity;
  for (const c of twins) {
    const t = findClip(s0, c.id)!.track;
    const room = sourceRoom(p, c, edge);
    if (edge === "start") {
      const prev = t.clips.filter((x) => end(x) <= c.start).reduce((m, x) => Math.max(m, end(x)), 0);
      low = Math.max(low, -room, ripple ? -Infinity : prev - c.start);
      high = Math.min(high, c.duration - one);
    } else {
      const next = t.clips.filter((x) => x.start >= end(c)).reduce((m, x) => Math.min(m, x.start), Infinity);
      low = Math.max(low, one - c.duration);
      high = Math.min(high, room, ripple ? Infinity : next - end(c));
    }
  }
  // With ripple the start keeps its place, and it is the end that moves. A source rarely ends on a frame of the timeline.
  const turn = edge === "start" && ripple ? -1 : 1;
  const base = edge === "start" && !ripple ? f0.clip.start : end(f0.clip);
  const [from, to] = turn > 0 ? [low, high] : [-high, -low];
  const dt = turn * within(p, base, turn * by, from, to);
  if (!dt) return p;
  return edit(p, seq, (s) => {
    const old = end(f0.clip);
    for (const t of twins) {
      const c = findClip(s, t.id)!.clip;
      if (edge === "start") {
        cutStart(c, dt);
        if (ripple) c.start -= dt;
      } else cutEnd(c, -dt);
    }
    if (ripple) shiftAfter(s, old, edge === "start" ? -dt : dt, new Set(twins.map((c) => c.id)));
  });
}
const partnersByLink = (s: Sequence, id: string) => {
  const c = findClip(s, id)?.clip;
  return c?.link ? s.tracks.flatMap((t) => t.clips.filter((x) => x.link === c.link).map((x) => x.id)) : [id];
};
/** Moves later clips and markers. A track is only pulled together as far as its own clips allow. */
function shiftAfter(s: Sequence, from: Ticks, by: Ticks, except: Set<string>): void {
  let dt = by;
  if (by < 0)
    for (const t of s.tracks.filter((x) => !x.locked)) {
      const later = t.clips.filter((c) => c.start >= from && !except.has(c.id));
      const first = Math.min(...later.map((c) => c.start));
      const before = t.clips.filter((c) => !later.includes(c)).reduce((m, c) => Math.max(m, end(c)), 0);
      if (later.length) dt = Math.max(dt, before - first);
    }
  for (const t of s.tracks) if (!t.locked) for (const c of t.clips) if (c.start >= from && !except.has(c.id)) c.start += dt;
  for (const m of s.markers ?? []) if (m.time >= from) m.time += dt;
}

/** Shows another part of the source without moving the clip. */
export function slip(p: Project, seq: string, id: string, by: Ticks): Project {
  const s0 = sequence(p, seq);
  const f = findClip(s0, id);
  if (!f || f.track.locked) return p;
  // Picture and sound may have been trimmed apart, so each limits how far both can go.
  let [low, high] = [-Infinity, Infinity];
  const all = clipsOf(s0, partnersByLink(s0, id));
  for (const c of all) {
    const total = c.freeze ? 0 : c.kind === "sequence" ? lengthOf(sequence(p, c.sequence ?? "")) : c.kind === "media" ? (mediaOf(p, c)?.duration ?? 0) : 0;
    if (!total) return p;
    low = Math.max(low, -c.sourceIn);
    high = Math.min(high, Math.max(0, total - consumed(c, c.duration) - c.sourceIn));
  }
  const dt = Math.round(clamp(by, low, high));
  if (!dt) return p;
  return edit(p, seq, (s) => {
    for (const c of all) findClip(s, c.id)!.clip.sourceIn = Math.max(0, c.sourceIn + dt);
  });
}
/** Moves a clip between its neighbors, which give and take the time. */
export function slide(p: Project, seq: string, id: string, by: Ticks): Project {
  const s0 = sequence(p, seq);
  const f = findClip(s0, id);
  if (!f || f.track.locked) return p;
  const one = frame(p.settings.fps);
  const { clip, track, index } = f;
  const [a, b] = [track.clips[index - 1], track.clips[index + 1]];
  const [left, right] = [a && end(a) === clip.start ? a : undefined, b && b.start === end(clip) ? b : undefined];
  const low = Math.max(left ? one - left.duration : (a ? end(a) : 0) - clip.start, right ? -sourceRoom(p, right, "start") : -Infinity);
  const high = Math.min(right ? right.duration - one : b ? b.start - end(clip) : Infinity, left ? sourceRoom(p, left, "end") : Infinity);
  const dt = within(p, clip.start, by, low, high);
  if (!dt) return p;
  return edit(p, seq, (s) => {
    const get = (c: Clip) => findClip(s, c.id)!.clip;
    if (left) cutEnd(get(left), -dt);
    if (right) cutStart(get(right), dt);
    get(clip).start += dt;
  });
}

// Cutting

/** Splits clips at a time. Without a selection, every clip there on an unlocked track. */
export function split(p: Project, seq: string, ids: Iterable<string> | undefined, at: Ticks): Project {
  const s0 = sequence(p, seq);
  const t = snapToFrame(p.settings.fps, at);
  const want = ids ? partners(s0, ids) : undefined;
  const hit = s0.tracks.filter((x) => !x.locked).flatMap((x) => x.clips.filter((c) => c.start < t && end(c) > t && (!want || want.has(c.id))));
  if (!hit.length) return p;
  const names = new Map<string, string>();
  const again = (k: string | undefined) => {
    if (!k) return undefined;
    if (!names.has(k)) names.set(k, uid());
    return names.get(k);
  };
  return edit(p, seq, (s) => {
    for (const { id } of hit) {
      const { clip, track, index } = findClip(s, id)!;
      const right: Clip = { ...(JSON.parse(JSON.stringify(clip)) as Clip), id: uid() };
      const [g, l] = [again(clip.group), again(clip.link)];
      if (g) right.group = g;
      if (l) right.link = l;
      const by = t - clip.start;
      cutStart(right, by);
      cutEnd(clip, end(clip) - t);
      right.audio.fadeIn = 0;
      delete right.animations.in;
      delete right.transitionIn;
      clip.audio.fadeOut = 0;
      delete clip.animations.out;
      delete clip.transitionOut;
      track.clips.splice(index + 1, 0, right);
    }
  });
}
export function remove(p: Project, seq: string, ids: Iterable<string>, ripple = false): Project {
  const s0 = sequence(p, seq);
  const mine = unlocked(s0, new Set(ids));
  if (!mine.size) return p;
  const gone = clipsOf(s0, mine);
  return edit(p, seq, (s) => {
    for (const t of s.tracks) t.clips = t.clips.filter((c) => !mine.has(c.id));
    if (!ripple) return;
    // Joined spans, closed from the back so that earlier positions stay valid
    const spans: [number, number][] = [];
    for (const c of [...gone].sort((a, b) => a.start - b.start)) {
      const last = spans[spans.length - 1];
      if (last && c.start <= last[1]) last[1] = Math.max(last[1], end(c));
      else spans.push([c.start, end(c)]);
    }
    for (const [a, b] of spans.reverse()) shiftAfter(s, b, a - b, new Set());
  });
}
/** Removes a stretch of time from all unlocked tracks, for example silence. */
export function removeTime(p: Project, seq: string, spans: { start: Ticks; end: Ticks }[], close = true): Project {
  let out = p;
  for (const x of [...spans].sort((a, b) => b.start - a.start)) {
    const [a, b] = [snapToFrame(p.settings.fps, x.start), snapToFrame(p.settings.fps, x.end)];
    if (b <= a) continue;
    out = split(split(out, seq, undefined, a), seq, undefined, b);
    const ids = sequence(out, seq).tracks.filter((t) => !t.locked).flatMap((t) => t.clips.filter((c) => c.start >= a && end(c) <= b).map((c) => c.id));
    out = edit(remove(out, seq, ids), seq, (s) => {
      if (close) shiftAfter(s, b, a - b, new Set());
    });
  }
  return out;
}
/** Closes the empty stretch at a time on one track. */
export function closeGap(p: Project, seq: string, track: string, at: Ticks): Project {
  const t = sequence(p, seq).tracks.find((x) => x.id === track);
  const next = t?.clips.find((c) => c.start > at);
  if (!t || t.locked || !next || t.clips.some((c) => c.start <= at && end(c) > at)) return p;
  const from = t.clips.filter((c) => end(c) <= at).reduce((m, c) => Math.max(m, end(c)), 0);
  return edit(p, seq, (s) => {
    for (const c of s.tracks.find((x) => x.id === track)!.clips) if (c.start >= next.start) c.start -= next.start - from;
  });
}

// Copies

/** Copies with new identifiers. Groups and links stay together among the copies. */
export function fresh(clips: Clip[]): Clip[] {
  const names = new Map<string, string>();
  const again = (k: string) => {
    if (!names.has(k)) names.set(k, uid());
    return names.get(k)!;
  };
  return clips.map((c) => {
    const d = JSON.parse(JSON.stringify(c)) as Clip;
    d.id = uid();
    if (d.group) d.group = again(d.group);
    if (d.link) d.link = again(d.link);
    return d;
  });
}
export interface Copied { clips: { clip: Clip; track: string; kind: TrackKind }[]; media: Media[] }
export function copy(p: Project, seq: string, ids: Iterable<string>): Copied {
  const s = sequence(p, seq);
  const want = new Set(ids);
  const clips = s.tracks.flatMap((t) => t.clips.filter((c) => want.has(c.id)).map((clip) => ({ clip, track: t.id, kind: t.kind })));
  const used = new Set(clips.map((c) => c.clip.media));
  return { clips, media: p.media.filter((m) => used.has(m.id)) };
}
export function paste(p: Project, seq: string, data: Copied, at: Ticks): { project: Project; ids: string[] } {
  if (!data.clips.length) return { project: p, ids: [] };
  const first = Math.min(...data.clips.map((c) => c.clip.start));
  const t = snapToFrame(p.settings.fps, Math.max(0, at));
  const known = new Set(p.sequences.map((q) => q.id));
  const copies = fresh(data.clips.map((c) => c.clip));
  const ids: string[] = [];
  let out: Project = { ...p, media: [...p.media, ...data.media.filter((m) => !p.media.some((x) => x.id === m.id))] };
  copies.forEach((c, i) => {
    if (c.sequence && (!known.has(c.sequence) || c.sequence === seq)) return;
    const r = add(out, seq, [c], t + c.start - first, data.clips[i]!.track);
    out = r.project;
    ids.push(...r.ids);
  });
  return { project: out, ids };
}

// Changes of clips

export function update(p: Project, seq: string, ids: Iterable<string>, f: (c: Clip, p: Project) => void): Project {
  const want = new Set(ids);
  return edit(p, seq, (s, d) => {
    for (const t of s.tracks) if (!t.locked) for (const c of t.clips) if (want.has(c.id)) f(c, d);
  });
}
/** The longest length up to `d` that ends on a frame. At least one frame, and never more source than there is. */
const lengthFrom = (p: Project, start: Ticks, d: number) => Math.max(snapDown(p, start + d + 2), frameToTicks(p.settings.fps, ticksToFrame(p.settings.fps, start) + 1)) - start;
/** A clip of a single frame at a high speed can need more source than is left. It then starts a little earlier. */
function keepInside(p: Project, c: Clip): void {
  const total = c.kind === "sequence" ? lengthOf(sequence(p, c.sequence ?? "")) : isEndless(mediaOf(p, c)) ? 0 : (mediaOf(p, c)?.duration ?? 0);
  if (total) c.sourceIn = clamp(c.sourceIn, 0, Math.max(0, total - consumed(c, c.duration)));
}
/** Changes the speed and the length with it, as far as the neighbors leave room. The rest ripples. */
export function setSpeed(p: Project, seq: string, ids: Iterable<string>, speed: number, ripple = true): Project {
  const v = clamp(speed, 0.05, 20);
  let out = p;
  for (const id of partners(sequence(p, seq), ids)) {
    const f = findClip(sequence(out, seq), id);
    if (!f || f.track.locked || f.clip.freeze || f.clip.speed === v || (f.clip.kind !== "media" && f.clip.kind !== "sequence")) continue;
    const old = f.clip;
    const d = lengthFrom(p, old.start, (old.duration * old.speed) / v);
    const next = f.track.clips[f.index + 1];
    out = edit(out, seq, (s) => {
      const { clip, track } = findClip(s, id)!;
      const k = d / clip.duration;
      clip.speed = v;
      clip.duration = d;
      keepInside(p, clip);
      for (const l of Object.values(clip.keyframes ?? {})) for (const x of l) x.t = Math.round(x.t * k);
      if (next && (ripple || end(clip) > next.start)) {
        const by = ripple && next.start === end(old) ? end(clip) - end(old) : Math.max(0, end(clip) - next.start);
        for (const c of track.clips) if (c.start >= next.start && c.id !== id) c.start += by;
      }
    });
  }
  return out;
}
/** A new ramp keeps the source range, so the clip becomes shorter or longer. */
export function setRamp(p: Project, seq: string, id: string, ramp: Clip["ramp"]): Project {
  const f = findClip(sequence(p, seq), id);
  if (!f || f.track.locked) return p;
  const used = consumed(f.clip, f.clip.duration);
  const mean = consumed({ ...f.clip, ramp, duration: SECOND }, SECOND) / SECOND;
  const d = lengthFrom(p, f.clip.start, used / Math.max(mean, 0.001));
  return edit(p, seq, (s) => {
    const { clip, track } = findClip(s, id)!;
    const old = end(clip);
    if (ramp?.length) clip.ramp = ramp;
    else delete clip.ramp;
    clip.duration = d;
    keepInside(p, clip);
    const next = track.clips.filter((c) => c.start >= old);
    const by = end(clip) - old;
    if (next.length && (by > 0 ? next[0]!.start < end(clip) : next[0]!.start === old)) for (const c of next) c.start += by;
  });
}
/** Separates the sound of a clip onto an audio track. */
export function detachAudio(p: Project, seq: string, ids: Iterable<string>): { project: Project; ids: string[] } {
  let out = p;
  const made: string[] = [];
  for (const c of clipsOf(sequence(p, seq), ids)) {
    const m = mediaOf(p, c);
    if (c.kind !== "media" || !m?.hasVideo || !m.hasAudio || c.audio.muted) continue;
    const link = c.link ?? uid();
    const sound: Clip = { ...fresh([c])[0]!, link, name: `${c.name} (sound)`, animations: {} };
    for (const k of ["effects", "grade", "masks", "chroma", "cutout", "backdrop", "transitionIn", "transitionOut"] as const) delete sound[k];
    if (sound.keyframes) sound.keyframes = Object.fromEntries(Object.entries(sound.keyframes).filter(([k]) => ["volume", "gainDb", "pan"].includes(k)));
    out = edit(out, seq, (s) => {
      const x = findClip(s, c.id)!.clip;
      x.audio.muted = true;
      x.link = link;
      const t = s.tracks.filter((y) => y.kind === "audio" && !y.locked && isFree(y, sound.start, end(sound))).pop() ?? placeTrack(s, "audio");
      t.clips.push(sound);
    });
    made.push(sound.id);
  }
  return { project: out, ids: made };
}
/** Whether a clip is sound only */
export const isSound = (p: Project, c: Clip, t: Track) => t.kind === "audio" || (c.kind === "media" && mediaOf(p, c)?.hasVideo === false);

/** Holds the picture at a time for a while. */
export function freezeAt(p: Project, seq: string, id: string, at: Ticks, length = 2 * SECOND): { project: Project; ids: string[] } {
  const f = findClip(sequence(p, seq), id);
  const t = snapToFrame(p.settings.fps, at);
  if (!f || f.track.locked || f.clip.freeze || t < f.clip.start || t >= end(f.clip)) return { project: p, ids: [] };
  const still: Clip = { ...fresh([f.clip])[0]!, name: `${f.clip.name} (still)`, start: t, duration: snapToFrame(p.settings.fps, length), freeze: true, reversed: false, speed: 1, sourceIn: Math.max(0, sourceTime(f.clip, t - f.clip.start)), animations: {} };
  delete still.ramp;
  delete still.keyframes;
  delete still.link;
  delete still.transitionIn;
  delete still.transitionOut;
  still.audio.muted = true;
  const cut = split(p, seq, [id], t);
  const project = edit(cut, seq, (s) => {
    shiftAfter(s, t, still.duration, new Set());
    findClip(s, id)!.track.clips.push(still);
  });
  return { project: t === f.clip.start ? edit(project, seq, () => undefined) : project, ids: [still.id] };
}
/** Puts clips into a sequence of their own. */
export function compound(p: Project, seq: string, ids: Iterable<string>, name: string): { project: Project; id?: string } {
  const s0 = sequence(p, seq);
  const mine = unlocked(s0, partners(s0, ids));
  const clips = clipsOf(s0, mine);
  if (!clips.length) return { project: p };
  const start = Math.min(...clips.map((c) => c.start));
  const stop = Math.max(...clips.map(end));
  const inner: Sequence = { id: uid(), name, tracks: s0.tracks.filter((t) => t.clips.some((c) => mine.has(c.id))).map((t) => ({ ...t, id: uid(), locked: false, solo: false, clips: t.clips.filter((c) => mine.has(c.id)).map((c) => ({ ...c, start: c.start - start })) })) };
  for (const t of inner.tracks) delete t.duck;
  const c = newClip("sequence", name, stop - start, { sequence: inner.id });
  const lane = s0.tracks.findIndex((t) => t.kind !== "audio" && t.clips.some((x) => mine.has(x.id)));
  const cleared = remove({ ...p, sequences: [...p.sequences, inner] }, seq, mine);
  const r = add(cleared, seq, [c], start, s0.tracks[lane]?.id);
  return { project: r.project, id: c.id };
}
/** The opposite of `compound`. */
export function uncompound(p: Project, seq: string, id: string): { project: Project; ids: string[] } {
  const c = findClip(sequence(p, seq), id)?.clip;
  const inner = p.sequences.find((q) => q.id === c?.sequence);
  if (!c || !inner) return { project: p, ids: [] };
  let out = remove(p, seq, [id]);
  const ids: string[] = [];
  for (const t of inner.tracks)
    for (const x of t.clips) {
      const [a, b] = [Math.max(x.start, c.sourceIn), Math.min(end(x), c.sourceIn + c.duration)];
      if (b <= a) continue;
      const y = fresh([x])[0]!;
      if (a > x.start) cutStart(y, a - x.start);
      if (b < end(x)) cutEnd(y, end(x) - b);
      const r = add(out, seq, [y], c.start + a - c.sourceIn);
      out = r.project;
      ids.push(...r.ids);
    }
  return { project: tidy(out), ids };
}
/** Drops sequences that nothing uses any more. */
export function tidy(p: Project): Project {
  const used = new Set([p.root]);
  let more = true;
  while (more) {
    more = false;
    for (const q of p.sequences) if (used.has(q.id)) for (const t of q.tracks) for (const c of t.clips) if (c.sequence && !used.has(c.sequence)) { used.add(c.sequence); more = true; }
  }
  return p.sequences.every((q) => used.has(q.id)) ? p : { ...p, sequences: p.sequences.filter((q) => used.has(q.id)) };
}
/** Swaps the source and keeps position, effects and length as far as the new source allows. */
export function replace(p: Project, seq: string, id: string, m: Media): Project {
  const media = p.media.some((x) => x.id === m.id) ? p.media : [...p.media, m];
  return edit({ ...p, media }, seq, (s, d) => {
    const c = findClip(s, id)?.clip;
    if (!c) return;
    c.kind = "media";
    c.media = m.id;
    c.name = m.name.replace(/\.[^.]+$/, "");
    delete c.cutout;
    delete c.sequence;
    if (isEndless(m)) return;
    c.sourceIn = 0;
    if (m.duration && !c.freeze && consumed(c, c.duration) > m.duration) {
      // Too short: play it slower rather than leave a hole, but not slower than half speed.
      const k = m.duration / consumed(c, c.duration);
      if (k >= 0.5 && m.hasVideo) c.speed *= k;
      else c.duration = Math.max(frame(d.settings.fps), snapDown(d, c.duration * k));
    }
  });
}
/** Puts a file into a slot. All clips of the slot show it. */
export function fillSlot(p: Project, slot: string, m: Media): Project {
  let out = p;
  for (const s of p.sequences) for (const t of s.tracks) for (const c of t.clips) if (c.media === slot) out = replace(out, s.id, c.id, m);
  return { ...out, media: out.media.filter((x) => x.id !== slot || x.id === m.id) };
}
export function group(p: Project, seq: string, ids: Iterable<string>, on: boolean): Project {
  const g = uid();
  return update(p, seq, on ? ids : partners(sequence(p, seq), ids), (c) => {
    if (on) c.group = g;
    else delete c.group;
  });
}

// Tracks and markers

export function addTrack(p: Project, seq: string, kind: TrackKind): Project {
  return edit(p, seq, (s) => void placeTrack(s, kind));
}
export function setTrack(p: Project, seq: string, id: string, v: Partial<Track>): Project {
  return edit(p, seq, (s) => {
    const t = s.tracks.find((x) => x.id === id);
    if (t) Object.assign(t, v);
  });
}
export function removeTrack(p: Project, seq: string, id: string): Project {
  return edit(p, seq, (s) => {
    s.tracks = s.tracks.filter((t) => t.id !== id);
    for (const t of s.tracks) if (t.duck?.source === id) delete t.duck;
  });
}
export function moveTrack(p: Project, seq: string, id: string, by: number): Project {
  const s0 = sequence(p, seq);
  const i = s0.tracks.findIndex((t) => t.id === id);
  const j = clamp(i + by, 0, s0.tracks.length - 1);
  if (i < 0 || i === j) return p;
  return edit(p, seq, (s) => void s.tracks.splice(j, 0, ...s.tracks.splice(i, 1)));
}
export function setMarker(p: Project, seq: string, m: Partial<Marker> & { id: string }): Project {
  return edit(p, seq, (s) => {
    s.markers ??= [];
    const old = s.markers.find((x) => x.id === m.id);
    if (old) Object.assign(old, m);
    else s.markers.push({ time: 0, label: "", color: "#eab308", ...m });
    s.markers.sort((a, b) => a.time - b.time);
  });
}
export function removeMarkers(p: Project, seq: string, ids: Iterable<string>): Project {
  const gone = new Set(ids);
  return edit(p, seq, (s) => {
    s.markers = (s.markers ?? []).filter((m) => !gone.has(m.id));
  });
}
export function setRange(p: Project, seq: string, inPoint: Ticks | undefined, outPoint: Ticks | undefined): Project {
  return edit(p, seq, (s) => {
    if (inPoint === undefined) delete s.inPoint;
    else s.inPoint = inPoint;
    if (outPoint === undefined) delete s.outPoint;
    else s.outPoint = outPoint;
  });
}

// Transitions

/** The clip before, if it touches */
export const before = (s: Sequence, id: string): Clip | undefined => {
  const f = findClip(s, id);
  const c = f && f.track.clips[f.index - 1];
  return c && end(c) === f.clip.start ? c : undefined;
};
/** A transition may take half of each clip. */
export function maxTransition(s: Sequence, id: string, side: "in" | "out"): Ticks {
  const f = findClip(s, id);
  if (!f) return 0;
  const prev = side === "in" ? before(s, id) : undefined;
  return prev ? Math.min(prev.duration, f.clip.duration) : f.clip.duration;
}
export function setTransition(p: Project, seq: string, id: string, side: "in" | "out", t: Transition | undefined): Project {
  const max = maxTransition(sequence(p, seq), id, side);
  return update(p, seq, [id], (c) => {
    const key = side === "in" ? "transitionIn" : "transitionOut";
    if (!t) delete c[key];
    else c[key] = { ...t, duration: Math.round(clamp(t.duration, 2 * frame(p.settings.fps), max)) };
  });
}
/** Seconds of a source beyond the edge that a transition would show, or how much is missing */
export function handleShortage(p: Project, seq: string, id: string): Ticks {
  const s = sequence(p, seq);
  const c = findClip(s, id)?.clip;
  const prev = before(s, id);
  if (!c?.transitionIn || !prev) return 0;
  const half = c.transitionIn.duration / 2;
  return Math.max(0, half - sourceRoom(p, prev, "end"), half - sourceRoom(p, c, "start"));
}

// Looking for positions

/** Edges, markers, the playhead and beats that a dragged edge may snap to */
export function snapPoints(p: Project, seq: string, except: Set<string>, extra: Ticks[] = []): Ticks[] {
  const s = sequence(p, seq);
  const out = new Set([0, ...extra, ...(s.markers ?? []).map((m) => m.time)]);
  for (const t of s.tracks) for (const c of t.clips) if (!except.has(c.id)) out.add(c.start).add(end(c));
  if (s.inPoint !== undefined) out.add(s.inPoint);
  if (s.outPoint !== undefined) out.add(s.outPoint);
  return [...out].sort((a, b) => a - b);
}
/** The correction that brings the closest of `edges` to a point within `reach` */
export function snapBy(edges: Ticks[], points: Ticks[], reach: Ticks): { by: Ticks; at?: Ticks } {
  let best: { by: Ticks; at?: Ticks } = { by: 0 };
  let near = reach;
  for (const e of edges)
    for (const q of points)
      if (Math.abs(q - e) < near) {
        near = Math.abs(q - e);
        best = { by: q - e, at: q };
      }
  return best;
}
/** Cuts a clip at every listed time inside of it, for example at beats or scene changes. */
export function splitAt(p: Project, seq: string, ids: Iterable<string>, times: Ticks[]): Project {
  const lanes = new Set(clipsOf(sequence(p, seq), ids).map((c) => findClip(sequence(p, seq), c.id)!.track.id));
  let out = p;
  for (const t of times) {
    const hit = sequence(out, seq).tracks.filter((x) => lanes.has(x.id)).flatMap((x) => x.clips.filter((c) => c.start < t && end(c) > t).map((c) => c.id));
    if (hit.length) out = split(out, seq, hit, t);
  }
  return out;
}
/** Moves the cuts of a track to the nearest beats, so that the pictures change with the music. */
export function cutsToBeats(p: Project, seq: string, track: string, beats: Ticks[]): Project {
  const t = sequence(p, seq).tracks.find((x) => x.id === track);
  if (!t || t.locked || !beats.length) return p;
  let out = p;
  for (const c of t.clips) {
    const now = findClip(sequence(out, seq), c.id)!.clip;
    const want = beats.filter((b) => b > now.start + frame(p.settings.fps)).reduce((a, b) => (Math.abs(b - end(now)) < Math.abs(a - end(now)) ? b : a), Infinity);
    if (Number.isFinite(want)) out = trim(out, seq, c.id, "end", want - end(now), true);
  }
  return out;
}

