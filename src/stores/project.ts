import { create } from "zustand";
import { call } from "@/lib/engine";
import * as ops from "@/timeline/ops";
import type { Clip, Media, Project, Sequence, Ticks, Track } from "@/types/project";

interface Step { project: Project; seq: string; trail: string[]; selection: string[]; label: string }
interface State {
  project: Project | null;
  /** Where the project is saved */
  file: string | null;
  /** The document as it was saved last. Anything else counts as changed. */
  saved: Project | null;
  /** The sequence in the timeline, and the ones it was opened from */
  seq: string;
  trail: string[];
  selection: string[];
  past: Step[];
  future: Step[];
  /** Changes with the same key become one step, for example while dragging. */
  merge: string | null;
  missing: string[];
  changed: string[];
}
const EMPTY: State = { project: null, file: null, saved: null, seq: "", trail: [], selection: [], past: [], future: [], merge: null, missing: [], changed: [] };
export const useProject = create<State>(() => EMPTY);

const LIMIT = 200;
export const current = (): Project => {
  const p = useProject.getState().project;
  if (!p) throw new Error("No project is open.");
  return p;
};
export const here = (): { p: Project; seq: string; s: Sequence } => {
  const p = current();
  const { seq } = useProject.getState();
  return { p, seq, s: ops.sequence(p, seq) };
};
export const isDirty = (s: State) => !!s.project && s.project !== s.saved;

export function openDocument(p: Project, o: { file?: string | null; missing?: string[]; changed?: string[]; dirty?: boolean } = {}): void {
  useProject.setState({ ...EMPTY, project: p, file: o.file ?? null, saved: o.dirty ? null : p, seq: p.root, missing: o.missing ?? [], changed: o.changed ?? [] });
}
export const closeDocument = () => useProject.setState(EMPTY);
/** After saving. The engine updates dates and relative paths, which is not an edit. */
export function markSaved(before: Project, after: Project, file: string): void {
  useProject.setState((s) => (s.project === before ? { project: after, saved: after, file } : { saved: before, file }));
}

type Result = Project | { project: Project; ids?: string[] };
/** Every change goes through here, so that all of them can be undone. `select` names the clips that are selected afterwards. */
export function edit(label: string, f: (p: Project, seq: string) => Result, o: { merge?: string; select?: boolean } = {}): boolean {
  const s = useProject.getState();
  if (!s.project) return false;
  const r = f(s.project, s.seq);
  const [next, ids] = "format" in r ? [r, undefined] : [r.project, r.ids];
  if (next === s.project) return false;
  const joined = o.merge !== undefined && s.merge === o.merge && s.past.length > 0;
  const step: Step = { project: s.project, seq: s.seq, trail: s.trail, selection: s.selection, label };
  const all = new Set(ops.sequence(next, s.seq).tracks.flatMap((t) => t.clips.map((c) => c.id)));
  useProject.setState({
    project: next,
    selection: ids && o.select !== false ? ids : s.selection.filter((x) => all.has(x)),
    past: joined ? s.past : [...s.past, step].slice(-LIMIT),
    future: [],
    merge: o.merge ?? null,
  });
  return true;
}
/** Ends a series of merged changes. */
export const settle = () => useProject.setState({ merge: null });

function travel(from: "past" | "future"): void {
  const s = useProject.getState();
  const step = s[from][s[from].length - 1];
  if (!step || !s.project) return;
  const now: Step = { project: s.project, seq: s.seq, trail: s.trail, selection: s.selection, label: step.label };
  const rest = s[from].slice(0, -1);
  useProject.setState({ project: step.project, seq: step.seq, trail: step.trail, selection: step.selection, merge: null, ...(from === "past" ? { past: rest, future: [...s.future, now] } : { future: rest, past: [...s.past, now] }) });
}
export const undo = () => travel("past");
export const redo = () => travel("future");

// Selection

export const select = (ids: string[]) => useProject.setState({ selection: ids });
/** Selects a clip with its partners. `alone` leaves them out, `add` keeps what is selected. */
export function pick(id: string, o: { add?: boolean; alone?: boolean } = {}): void {
  const { s } = here();
  const { selection } = useProject.getState();
  const mine = o.alone ? new Set([id]) : ops.partners(s, [id]);
  if (!o.add) return select([...mine]);
  select(selection.includes(id) ? selection.filter((x) => !mine.has(x)) : [...new Set([...selection, ...mine])]);
}
export function selected(): Clip[] {
  const { s } = here();
  return ops.clipsOf(s, useProject.getState().selection);
}
/** The clip that the inspector shows. Of a picture and its sound, that is the picture. */
export function focused(p: Project | null, seq: string, selection: string[]): { clip: Clip; track: Track; media?: Media } | undefined {
  if (!p || !selection.length) return undefined;
  const s = ops.sequence(p, seq);
  const all = selection.map((id) => ops.findClip(s, id)).filter((x) => x !== undefined);
  const f = all.find((x) => x.track.kind !== "audio") ?? all[0];
  return f && { clip: f.clip, track: f.track, media: ops.mediaOf(p, f.clip) };
}
/** Changes the selected clips. */
export const change = (label: string, f: (c: Clip, p: Project) => void, merge?: string) => edit(label, (p, seq) => ops.update(p, seq, useProject.getState().selection, f), { merge });

// Sequences

export function enter(id: string): void {
  const s = useProject.getState();
  if (s.project?.sequences.some((q) => q.id === id)) useProject.setState({ seq: id, trail: [...s.trail, s.seq], selection: [], merge: null });
}
export function leave(to?: string): void {
  const s = useProject.getState();
  const i = to === undefined ? s.trail.length - 1 : s.trail.indexOf(to);
  if (i >= 0) useProject.setState({ seq: s.trail[i]!, trail: s.trail.slice(0, i), selection: [], merge: null });
}

// Media

/** Adds media without creating duplicates and returns the entries of the project. Not a step of its own in the history. */
export function addMedia(list: Media[]): Media[] {
  const { project } = useProject.getState();
  if (!project) return [];
  const out: Media[] = [];
  const fresh: Media[] = [];
  for (const m of list) {
    const known = [...project.media, ...fresh].find((x) => !x.placeholder && x.fingerprint === m.fingerprint && x.path === m.path);
    if (!known) fresh.push(m);
    out.push(known ?? m);
  }
  if (fresh.length) useProject.setState({ project: { ...project, media: [...project.media, ...fresh] } });
  return out;
}
export const setMedia = (id: string, v: Partial<Media>) =>
  useProject.setState((s) => (s.project ? { project: { ...s.project, media: s.project.media.map((m) => (m.id === id ? { ...m, ...v } : m)) } } : s));
export function relink(found: [string, Media][]): void {
  const by = new Map(found);
  edit("Relink media", (p) => ({ ...p, media: p.media.map((m) => (by.has(m.id) ? { ...by.get(m.id)!, id: m.id, name: m.name, beats: m.beats } : m)) }));
  useProject.setState((s) => ({ missing: s.missing.filter((id) => !by.has(id)), changed: s.changed.filter((id) => !by.has(id)) }));
}
export const usesOf = (p: Project, media: string) => p.sequences.reduce((n, q) => n + q.tracks.reduce((k, t) => k + t.clips.filter((c) => c.media === media).length, 0), 0);

/** Sends the document to the engine shortly after each change. */
let sent: { project: Project | null; seq: string } = { project: null, seq: "" };
let timer: ReturnType<typeof setTimeout> | undefined;
let loading: Promise<unknown> = Promise.resolve();
export function startSync(failed: (e: unknown) => void): () => void {
  const push = () => {
    timer = undefined;
    const { project, seq } = useProject.getState();
    if (!project || (sent.project === project && sent.seq === seq)) return;
    sent = { project, seq };
    loading = call("load", { project, sequence: seq }).catch(failed);
  };
  const off = useProject.subscribe((s) => {
    if (s.project && (s.project !== sent.project || s.seq !== sent.seq)) timer ??= setTimeout(push, 25);
  });
  push();
  return () => {
    off();
    clearTimeout(timer);
    timer = undefined;
    sent = { project: null, seq: "" };
  };
}
/** Waits until the engine knows the latest document. */
export async function synced(): Promise<void> {
  while (timer !== undefined) await new Promise((r) => setTimeout(r, 10));
  await loading;
}
/** A change of the length matters for playback. */
export const duration = (): Ticks => ops.lengthOf(here().s);
