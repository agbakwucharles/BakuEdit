/** Templates: projects with places for media and text of their own */
import { call } from "@/lib/engine";
import { beatTimes, findBeats } from "@/lib/tools";
import { uid } from "@/lib/utils";
import { beginWith } from "@/lib/document";
import { type Asset, takeAsset, useLibrary } from "@/stores/library";
import { current, edit } from "@/stores/project";
import * as ops from "@/timeline/ops";
import type { Clip, Media, Project, Ticks } from "@/types/project";

export interface AudioHint { categories: string[]; moods: string[]; bpm: [number, number] | null }
export interface TemplateInfo { id: string; name: string; description: string; category: string; tags: string[]; author: string; version: string; license: string; audio: AudioHint; width: number; height: number; own: boolean; duration: Ticks; slots: number; fields: number }
export interface Template { format: string; formatVersion: number; id: string; name: string; description: string; category: string; tags: string[]; author: string; version: string; license: string; poster: Ticks; audio: AudioHint; project: Project }
export const CATEGORIES = ["Social media", "Fitness", "Business", "Creator", "Educational", "Cinematic", "Creative", "Lifestyle", "Other"];
export const getTemplate = (id: string) => call<Template>("templateGet", { id });

export const slotsOf = (p: Project) => p.media.filter((m) => m.placeholder);
export const fieldsOf = (p: Project) => p.sequences.flatMap((s) => s.tracks.flatMap((t) => t.clips.filter((c) => c.field && c.text)));

/** Makes everything slower or faster, with all times inside of the clips. Media keeps its own speed. */
export function stretch(p: Project, k: number): Project {
  if (k === 1) return p;
  const n = (t: Ticks) => Math.round(t * k);
  const clip = (c: Clip): Clip => {
    const d = structuredClone(c);
    d.start = n(c.start);
    d.duration = Math.max(1, n(c.start + c.duration) - d.start);
    for (const l of Object.values(d.keyframes ?? {})) for (const x of l) x.t = n(x.t);
    for (const a of Object.values(d.animations)) if (a) a.duration = n(a.duration);
    for (const t of [d.transitionIn, d.transitionOut]) if (t) t.duration = n(t.duration);
    if (d.text?.reveal) Object.assign(d.text.reveal, { duration: n(d.text.reveal.duration), stagger: n(d.text.reveal.stagger) });
    if (d.text?.words) d.text.words = d.text.words.map(n);
    Object.assign(d.audio, { fadeIn: n(d.audio.fadeIn), fadeOut: n(d.audio.fadeOut) });
    return d;
  };
  return { ...p, sequences: p.sequences.map((s) => ({ ...s, markers: s.markers?.map((m) => ({ ...m, time: n(m.time) })), tracks: s.tracks.map((t) => ({ ...t, clips: t.clips.map(clip) })) })) };
}
/** Puts a file into a slot. All clips of the slot show it. */
export function fillSlot(p: Project, slot: string, m: Media): Project {
  let out = p;
  for (const s of p.sequences) for (const t of s.tracks) for (const c of t.clips) if (c.media === slot) out = ops.replace(out, s.id, c.id, m);
  return { ...out, media: out.media.filter((x) => x.id !== slot || x.id === m.id) };
}
export interface Choices { name: string; slots: Record<string, Media>; texts: Record<string, string>; size: [number, number]; pace: number }
export function fill(t: Template, o: Choices): Project {
  let p = structuredClone(t.project);
  const now = new Date().toISOString();
  p = { ...p, id: uid(), name: o.name.trim() || t.name, createdAt: now, modifiedAt: now, origin: { template: t.id, name: t.name, author: t.author, license: t.license }, settings: { ...p.settings, width: o.size[0], height: o.size[1] } };
  p = stretch(p, o.pace);
  for (const s of p.sequences) for (const k of s.tracks) for (const c of k.clips) if (c.text && o.texts[c.id] !== undefined) c.text.content = o.texts[c.id]!;
  for (const [slot, m] of Object.entries(o.slots)) p = fillSlot(p, slot, m);
  return p;
}
/** Opens the finished project. Sounds that the template names by reference come from the library when they are there. */
export async function start(t: Template, o: Choices & { beats: boolean }): Promise<void> {
  beginWith(fill(t, o));
  const p = current();
  for (const m of p.media.filter((x) => x.asset && !x.path)) {
    if (!useLibrary.getState().assets.some((a) => a.id === m.asset!.id)) continue;
    const got = await takeAsset(m.asset!.id);
    if (got) edit("Template sound", (x) => fillSlot(x, m.id, got));
  }
  if (!o.beats) return;
  for (const m of current().media.filter((x) => x.kind === "audio" && !x.placeholder && !x.beats)) await findBeats(m);
  const { root } = current();
  const beats = beatTimes(current(), root);
  if (beats.length) edit("Cut to the beat", (x) => ops.sequence(x, root).tracks.filter((k) => k.kind === "video").reduce((q, k) => ops.cutsToBeats(q, root, k.id, beats), x));
}
/** Songs of the library that fit, best first */
export function suggestions(assets: Asset[], a: AudioHint): Asset[] {
  const score = (x: { category: string; moods: string[]; bpm: number | null; path: string | null }) =>
    (a.categories.includes(x.category) ? 3 : 0) + x.moods.filter((m) => a.moods.includes(m)).length + (a.bpm && x.bpm && x.bpm >= a.bpm[0] && x.bpm <= a.bpm[1] ? 1 : 0) + (x.path ? 0.5 : 0);
  return assets.filter((x) => x.kind === "music" && (x.path || x.remote)).map((x) => ({ x, s: score(x) })).filter((y) => y.s >= 1).sort((p, q) => q.s - p.s).slice(0, 12).map((y) => y.x);
}

/** What music fits a template, taken from the songs of the library that it uses */
export function hintOf(media: Media[]): AudioHint {
  const songs = media.flatMap((m) => useLibrary.getState().assets.filter((a) => a.kind === "music" && a.id === m.asset?.id));
  const bpm = songs.flatMap((a) => (a.bpm ? [a.bpm] : []));
  return { categories: [...new Set(songs.map((a) => a.category))], moods: [...new Set(songs.flatMap((a) => a.moods))], bpm: bpm.length ? [Math.min(...bpm) - 10, Math.max(...bpm) + 10] : null };
}
/** Makes a template from the open project, or from one of its sequences. */
export function toTemplate(p: Project, seq: string, about: Omit<Template, "format" | "formatVersion" | "project">, slots: Record<string, string>, fields: Record<string, string>): Template {
  const keep = ops.tidy({ ...structuredClone(p), root: seq });
  const used = new Set(keep.sequences.flatMap((s) => s.tracks.flatMap((t) => t.clips.map((c) => c.media))));
  const project: Project = {
    ...keep,
    id: about.id,
    name: about.name,
    media: keep.media.filter((m) => used.has(m.id)).map((m) => (slots[m.id] !== undefined ? { ...m, name: slots[m.id]!, placeholder: slots[m.id]!, asset: undefined } : m)),
    sequences: keep.sequences.map((s) => ({ ...s, tracks: s.tracks.map((t) => ({ ...t, clips: t.clips.map((c) => ({ ...c, field: fields[c.id] })) })) })),
  };
  delete project.origin;
  return { format: "bakuedit-template", formatVersion: 1, ...about, project };
}
