/** Work that the engine does for a clip in the background. Each result is an ordinary, undoable edit. */
import { clipTime, consumed } from "@/animations/evaluate";
import { type Cue, addCaptions } from "@/lib/document";
import { natural, pointOnCanvas } from "@/lib/place";
import { SECOND, frame } from "@/lib/time";
import { clamp, plural, uid } from "@/lib/utils";
import { job } from "@/stores/jobs";
import { addMedia, edit, here, setMedia } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { toast } from "@/stores/toasts";
import * as ops from "@/timeline/ops";
import type { Clip, Keyframe, Media, Project, Ticks } from "@/types/project";

const range = (c: Clip): { from: Ticks; to: Ticks } => ({ from: c.sourceIn, to: c.sourceIn + Math.max(1, c.freeze ? 1 : consumed(c, c.duration)) });
/** The clip as it is now. It may have changed while the work was running. */
function again(id: string): { p: Project; seq: string; clip: Clip; media: Media } | undefined {
  const { p, seq, s } = here();
  const f = ops.findClip(s, id);
  const media = f && ops.mediaOf(p, f.clip);
  return f && media ? { p, seq, clip: f.clip, media } : undefined;
}
/** Consecutive keyframes must have different times. */
function tidyKeys(k: Keyframe[]): Keyframe[] {
  const out: Keyframe[] = [];
  for (const x of k.sort((a, b) => a.t - b.t)) if (!out.length || x.t > out[out.length - 1]!.t) out.push(x);
  return out;
}

/** Captions for the spoken clips in the timeline, or for some of them */
export async function transcribe(ids?: string[]): Promise<void> {
  const { p, s } = here();
  const cfg = useSettings.getState();
  const wanted = s.tracks.filter((t) => !t.muted).flatMap((t) => t.clips.filter((c) => !c.disabled && !c.audio.muted && c.kind === "media" && !c.freeze && !c.reversed && (ids ? ids.includes(c.id) : true) && ops.mediaOf(p, c)?.hasAudio));
  // Music from the library has no words.
  const list = ids ? wanted : wanted.filter((c) => !ops.mediaOf(p, c)?.asset);
  if (!list.length) return toast("No clip with speech was found. Select one with sound.", "warn");
  const cues: Cue[] = [];
  for (const c of list) {
    const media = ops.mediaOf(p, c)!;
    const r = await job<{ language: string; cues: Cue[] }>("transcribe", { media, ...range(c), options: { model: cfg.captionModel, language: cfg.captionLanguage, width: p.settings.height > p.settings.width ? 26 : 42 } });
    const now = again(c.id)?.clip;
    if (!now) continue;
    for (const q of r.cues) {
      const [a, b] = [clipTime(now, Math.max(q.start, now.sourceIn)), clipTime(now, Math.min(q.end, range(now).to))];
      if (a === undefined || b === undefined || b <= a) continue;
      cues.push({ start: now.start + a, end: now.start + b, text: q.text, words: q.words.map((w) => Math.max(0, (clipTime(now, q.start + w) ?? a) - a)) });
    }
  }
  if (!cues.length) return toast("No speech was found.", "warn");
  addCaptions(cues.sort((a, b) => a.start - b.start), "Automatic captions");
  toast(`Made ${plural(cues.length, "caption")}. Read them before you publish: names and rare words are often wrong.`, "ok");
}

export interface Silence { spans: { start: Ticks; end: Ticks }[]; total: Ticks }
/** Finds quiet parts and returns them as times in the timeline, with some room around speech. */
export async function findSilence(id: string, threshold: number, min: number, pad: number): Promise<Silence> {
  const f = again(id);
  if (!f) return { spans: [], total: 0 };
  const raw = await job<{ start: Ticks; end: Ticks }[]>("silence", { media: f.media, threshold, min });
  const c = again(id)?.clip;
  if (!c) return { spans: [], total: 0 };
  const { from, to } = range(c);
  const spans = raw.flatMap((x) => {
    const [a, b] = [clipTime(c, clamp(x.start + pad * SECOND, from, to)), clipTime(c, clamp(x.end - pad * SECOND, from, to))];
    return a === undefined || b === undefined || Math.abs(b - a) < 0.1 * SECOND || x.end <= from || x.start >= to ? [] : [{ start: c.start + Math.min(a, b), end: c.start + Math.max(a, b) }];
  });
  return { spans, total: spans.reduce((n, x) => n + x.end - x.start, 0) };
}
export const removeSilence = (s: Silence) => edit("Remove silence", (p, seq) => ops.removeTime(p, seq, s.spans));

export async function cutScenes(id: string, sensitivity: number): Promise<void> {
  const f = again(id);
  if (!f) return;
  const cuts = await job<Ticks[]>("scenes", { media: f.media, threshold: 0.6 - sensitivity * 0.5 });
  const c = again(id)?.clip;
  if (!c) return;
  const times = cuts.flatMap((t) => {
    const x = clipTime(c, t);
    return x === undefined ? [] : [c.start + x];
  });
  if (!times.length || !edit("Split at scenes", (p, seq) => ops.splitAt(p, seq, ops.partners(ops.sequence(p, seq), [id]), times))) return toast("No scene changes were found.", "warn");
  toast(`Found ${plural(times.length, "scene change")}.`, "ok");
}

export interface Beats { bpm: number; confidence: number; beats: Ticks[] }
export async function findBeats(m: Media): Promise<void> {
  const r = await job<Beats>("beats", { media: m });
  setMedia(m.id, { beats: r.beats });
  if (!r.beats.length) toast("No beat was found.", "warn");
  else toast(`${Math.round(r.bpm)} beats per minute${r.confidence < 0.35 ? ", but the rhythm is unclear" : ""}.`, r.confidence < 0.35 ? "warn" : "ok");
}
/** Beats of all audible clips that were analyzed, as times in the timeline */
export function beatTimes(p: Project, seq: string): Ticks[] {
  const out: Ticks[] = [];
  for (const t of ops.sequence(p, seq).tracks)
    for (const c of t.clips) {
      const beats = ops.mediaOf(p, c)?.beats;
      if (!beats?.length || c.disabled || c.audio.muted || t.muted) continue;
      for (const b of beats) {
        const x = clipTime(c, b);
        if (x !== undefined) out.push(c.start + x);
      }
    }
  return out.sort((a, b) => a - b);
}
export function cutToBeats(track: string): void {
  const { p, seq } = here();
  const beats = beatTimes(p, seq);
  if (!beats.length) return toast("Find the beats of a music clip first. Select it and open the Audio tab.", "warn");
  if (!edit("Cut to the beat", (x) => ops.cutsToBeats(x, seq, track, beats))) toast("The cuts of this track are on the beat already, or the clips have no spare material.", "info");
}

/** Sets the gain so that the clip reaches a loudness without passing the peak limit. */
export async function normalize(ids: string[], target = -16): Promise<void> {
  let limited = 0;
  for (const id of ids) {
    const f = again(id);
    if (!f?.media.hasAudio) continue;
    const l = await job<{ integrated: number; peak: number; range: number }>("loudness", { media: f.media, ...range(f.clip) });
    if (!Number.isFinite(l.integrated) || l.integrated < -69) continue;
    const [want, room] = [target - l.integrated, -1 - l.peak];
    if (want > room) limited++;
    edit("Normalize", (p, seq) => ops.update(p, seq, [id], (c) => {
      c.audio.gainDb = Math.round(clamp(Math.min(want, room), -30, 30) * 10) / 10;
      c.audio.volume = 1;
    }));
  }
  if (limited) toast("The peaks leave no room to reach the target. Compression would allow a higher level.", "warn");
}

export async function removeBackground(id: string): Promise<void> {
  const f = again(id);
  if (!f) return;
  const cache = await job<string>("cutout", { media: f.media, ...range(f.clip) });
  edit("Remove the background", (p, seq) => ops.update(p, seq, [id], (c) => void (c.cutout = { cache, grow: 0, feather: 0.1 })));
}
export async function stabilize(id: string, strength: number): Promise<void> {
  const f = again(id);
  if (!f) return;
  const r = await job<{ media: Media; method: string }>("stabilize", { media: f.media, strength });
  const m = addMedia([{ ...r.media, name: `${f.media.name} (steady)` }])[0];
  if (m) edit("Stabilize", (p, seq) => ops.update(p, seq, [id], (c) => void (c.media = m.id)));
  if (r.method === "deshake") toast("This FFmpeg has no vid.stab, so the simpler method was used.", "info");
}

/** Keeps the subject in the frame, for example when a wide video becomes a tall one. */
export async function reframe(id: string): Promise<void> {
  const f = again(id);
  if (!f) return;
  const centers = await job<{ t: Ticks; x: number; y: number }[]>("reframe", { media: f.media, ...range(f.clip) });
  const now = again(id);
  if (!now) return;
  const { width: cw, height: ch } = now.p.settings;
  const [w, h] = natural(now.media.width, now.media.height, "cover", cw, ch);
  const k = Math.max(1, now.clip.transform.scale);
  const keys = (of: "x" | "y", size: number, room: number) =>
    tidyKeys(centers.flatMap((c) => {
      const t = clipTime(now.clip, c.t);
      return t === undefined ? [] : [{ t, v: clamp((0.5 - c[of]) * size, -room, room), e: "easeInOut" as const }];
    }));
  edit("Reframe", (p, seq) =>
    ops.update(p, seq, [id], (c) => {
      c.transform = { ...c.transform, fit: "cover", rotation: 0, scale: k, x: 0, y: 0 };
      c.keyframes = { ...c.keyframes, x: keys("x", (w * k) / cw, ((w * k) / cw - 1) / 2), y: keys("y", (h * k) / ch, ((h * k) / ch - 1) / 2) };
    }));
}

export interface Region { x: number; y: number; w: number; h: number }
/** Follows a part of the picture. The path moves another clip, or a mask of the same clip. */
export async function follow(id: string, region: Region, target: { clip: string } | "mask"): Promise<void> {
  const f = again(id);
  if (!f) return;
  const path = await job<{ points: { t: Ticks; x: number; y: number; scale: number; score: number }[]; lost: boolean }>("track", { media: f.media, region, ...range(f.clip) });
  const now = again(id);
  if (!now) return;
  const one = frame(now.p.settings.fps);
  // Ten positions per second are smooth and stay editable.
  const points: { t: Ticks; x: number; y: number; scale: number }[] = [];
  for (const q of path.points) {
    const t = clipTime(now.clip, q.t);
    if (t !== undefined && (!points.length || t - points[points.length - 1]!.t >= Math.max(one, SECOND / 10))) points.push({ ...q, t });
  }
  if (points.length < 2) return toast("The region was lost at once. Choose a part with clear edges.", "warn");
  if (target === "mask") {
    const mask = uid();
    edit("Mask that follows", (p, seq) =>
      ops.update(p, seq, [id], (c) => {
        c.masks = [...(c.masks ?? []), { id: mask, kind: "ellipse", invert: false, feather: 0.05, ...region, rotation: 0, points: [] }];
        const k = (g: (q: (typeof points)[number]) => number) => points.map((q) => ({ t: q.t, v: g(q), e: "linear" as const }));
        c.keyframes = { ...c.keyframes, [`mask.${mask}.x`]: k((q) => q.x), [`mask.${mask}.y`]: k((q) => q.y), [`mask.${mask}.w`]: k((q) => region.w * q.scale), [`mask.${mask}.h`]: k((q) => region.h * q.scale) };
      }));
  } else {
    edit("Follow the picture", (p, seq) => {
      const other = ops.findClip(ops.sequence(p, seq), target.clip)?.clip;
      if (!other) return p;
      const shift = now.clip.start - other.start;
      const at = points.map((q) => ({ t: q.t + shift, xy: pointOnCanvas(p, now.clip, now.media, q.t, q.x, q.y), scale: q.scale })).filter((q) => q.t >= 0 && q.t <= other.duration);
      if (at.length < 2) return p;
      // The layer keeps its distance from the point that it follows.
      const here0 = [other.transform.x - at[0]!.xy[0], other.transform.y - at[0]!.xy[1]] as const;
      return ops.update(p, seq, [other.id], (c) => {
        c.keyframes = { ...c.keyframes, x: at.map((q) => ({ t: q.t, v: q.xy[0] + here0[0], e: "linear" })), y: at.map((q) => ({ t: q.t, v: q.xy[1] + here0[1], e: "linear" })), scale: at.map((q) => ({ t: q.t, v: other.transform.scale * q.scale, e: "linear" })) };
      });
    });
  }
  if (path.lost) toast("The region was lost before the end. After that, the last position stays.", "warn");
}
export const layersBeside = (id: string): Clip[] => {
  const { s } = here();
  const me = ops.findClip(s, id)?.clip;
  return me ? s.tracks.filter((t) => t.kind !== "audio" && t.kind !== "adjustment" && !t.locked).flatMap((t) => t.clips.filter((c) => c.id !== id && c.start < ops.end(me) && ops.end(c) > me.start)) : [];
};
