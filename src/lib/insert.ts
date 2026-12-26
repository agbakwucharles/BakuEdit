/** Puts things from the browser into the timeline or onto clips. Dragging and buttons end up here. */
import { ANIMATIONS, TEXTS, animationDef, defaults, effectDef, transitionDef } from "@/animations/presets";
import { NEUTRAL } from "@/lib/document";
import type { Dragged } from "@/lib/drag";
import { call } from "@/lib/engine";
import { SECOND, frame, ticks } from "@/lib/time";
import { uid } from "@/lib/utils";
import { type Asset, takeAsset, useLibrary } from "@/stores/library";
import { usePlayer } from "@/stores/player";
import { usePresets, type Body } from "@/stores/presets";
import { addMedia, current, edit, here, useProject } from "@/stores/project";
import { report, toast } from "@/stores/toasts";
import { useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import { SHAPES, type Clip, type Media, type Project, type Ticks } from "@/types/project";
import stickers from "../../presets/stickers.json";

export interface Sticker { id: string; name: string; tags: string[]; svg: string }
export const STICKERS = stickers as Sticker[];
export const LAYERS = [
  { id: "adjustment", name: "Adjustment layer", hint: "Effects and colors for everything below it" },
  { id: "solid", name: "Color", hint: "A plain background" },
  { id: "gradient", name: "Gradient", hint: "A background of two colors" },
];

export interface Place { time?: Ticks; track?: string; clip?: string; insert?: boolean }
const isLook = (k: Dragged["kind"]) => k === "animation" || k === "effect" || k === "filter" || k === "preset" || k === "transition";

/** Whether something belongs onto a clip instead of a free place */
export const needsClip = (d: Dragged): boolean => isLook(d.kind);

export async function insert(d: Dragged, at: Place = {}): Promise<void> {
  if (!useProject.getState().project) return;
  if (isLook(d.kind)) return apply(d as Extract<Dragged, { id: string }>, at.clip ? [at.clip] : useProject.getState().selection);
  const time = at.time ?? usePlayer.getState().time;
  const clips = await make(d);
  if (!clips.length) return;
  edit(clips.length === 1 ? `Add ${clips[0]!.name}` : `Add ${clips.length} clips`, (p, seq) => (at.insert ? ops.insert : ops.add)(p, seq, clips, time, at.track));
}
async function make(d: Dragged): Promise<Clip[]> {
  const p = current();
  switch (d.kind) {
    case "media":
      return d.ids.flatMap((id) => {
        const m = p.media.find((x) => x.id === id);
        return m ? [ops.clipFromMedia(p, m)] : [];
      });
    case "asset": {
      const m = await takeAsset(d.id);
      if (!m) return [];
      const a = useLibrary.getState().assets.find((x) => x.id === d.id);
      const c = ops.clipFromMedia(current(), m);
      // Music under a video is usually wanted quieter, with an end that does not stop abruptly.
      if (a?.kind === "music") Object.assign(c.audio, { fadeOut: Math.min(SECOND, c.duration / 2) });
      return [c];
    }
    case "text":
      return [textFromPreset(p, d.id)];
    case "shape":
      return [ops.shapeClip({ kind: SHAPES.find((s) => s === d.id) ?? "rectangle", ...(d.id === "line" || d.id === "arrow" ? { h: d.id === "line" ? 0.02 : 0.16, w: 0.5, stroke: "#ef2f2f", strokeWidth: 0.012 } : {}) }, 5 * SECOND)];
    case "sticker": {
      const m = addMedia([await call<Media>("sticker", { id: d.id })])[0];
      if (!m) return [];
      const c = ops.clipFromMedia(current(), m);
      c.transform.scale = 0.35;
      return [c];
    }
    case "layer":
      return [layer(d.id)];
    default:
      return [];
  }
}
const layer = (id: string): Clip =>
  id === "adjustment"
    ? ops.newClip("adjustment", "Adjustment", 5 * SECOND)
    : id === "solid"
      ? ops.newClip("solid", "Color", 5 * SECOND, { color: "#1f2937" })
      : ops.newClip("shape", "Gradient", 5 * SECOND, { shape: { ...ops.shapeClip({}, 1).shape!, w: 3, h: 1.2, fill: "#ef2f2f", fill2: "#1b0f3b", angle: 60 } });

export function textFromPreset(p: Project, id: string): Clip {
  const t = TEXTS.find((x) => x.id === id);
  // Sizes in the presets fit wide videos. On tall ones, the width decides.
  const k = Math.min(1, p.settings.width / p.settings.height);
  const c = ops.textClip({ ...t?.text, size: (t?.text.size ?? 0.09) * (k < 1 ? Math.max(k, 0.55) : 1), ...(k < 1 ? { width: Math.max(0.86, t?.text.width ?? 0) } : {}) }, 4 * SECOND, { name: t?.name ?? "Text" });
  if (!t) return c;
  c.transform.x = k < 1 ? 0 : (t.x ?? 0);
  c.transform.y = t.y ?? 0;
  for (const slot of ["in", "out", "loop"] as const) {
    const a = t[slot] && animationDef(t[slot]);
    if (a) c.animations[slot] = { preset: a.id, duration: ticks(a.duration), intensity: 1, direction: 0, repeat: 0 };
  }
  if (t.effects) c.effects = t.effects.map((e) => ({ id: uid(), kind: e.kind!, enabled: true, params: { ...e.params } }));
  if (t.scroll) {
    c.duration = 10 * SECOND;
    c.keyframes = { y: [{ t: 0, v: 0.9, e: "linear" }, { t: c.duration, v: -0.9, e: "linear" }] };
  }
  return c;
}

/** Puts a look onto clips. */
export function apply(d: Extract<Dragged, { id: string }>, ids: string[]): void {
  if (!ids.length) return toast("Select a clip first, or drag this onto one.", "warn");
  const { p, s, seq } = here();
  const clips = ops.clipsOf(s, ids).filter((c) => !ops.findClip(s, c.id)!.track.locked && !ops.isSound(p, c, ops.findClip(s, c.id)!.track));
  if (!clips.length) return toast("This needs a clip with a picture on an unlocked track.", "warn");
  const mine = clips.map((c) => c.id);
  const one = frame(p.settings.fps);
  switch (d.kind) {
    case "transition": {
      const def = transitionDef(d.id);
      edit(`Transition ${def?.name}`, (x) => mine.reduce((q, id) => ops.setTransition(q, seq, id, "in", { kind: d.id, duration: Math.round(SECOND / 2), ease: "easeInOut", params: defaults(def) }), x));
      const short = mine.some((id) => ops.handleShortage(current(), seq, id) > one);
      if (short) toast("One of the clips has no spare material at the cut. Its last picture stands still during the transition.", "warn");
      return;
    }
    case "animation": {
      const a = ANIMATIONS.find((x) => x.id === d.id);
      if (!a) return;
      edit(`Animation ${a.name}`, (x) => ops.update(x, seq, mine, (c) => void (c.animations[a.category] = { preset: a.id, duration: Math.min(c.duration, ticks(a.duration)), intensity: 1, direction: 0, repeat: 0 })));
      useUi.setState({ tab: "animate" });
      return;
    }
    case "effect": {
      const def = effectDef(d.id);
      if (!def) return;
      edit(`Effect ${def.name}`, (x) => ops.update(x, seq, mine, (c) => void (c.effects = [...(c.effects ?? []), { id: uid(), kind: def.id, enabled: true, params: defaults(def) }])));
      useUi.setState({ tab: "effects" });
      return;
    }
    case "filter":
      edit("Filter", (x) => ops.update(x, seq, mine, (c) => void (c.grade = { ...(c.grade ?? NEUTRAL), filter: d.id, filterAmount: 1 })));
      useUi.setState({ tab: "color" });
      return;
    case "preset": {
      const x = usePresets.getState().list.find((y) => y.id === d.id);
      if (x) edit(`Preset ${x.name}`, (q) => ops.update(q, seq, mine, (c) => putPreset(c, x.body)));
    }
  }
}
function putPreset(c: Clip, b: Body): void {
  if (b.effects) c.effects = b.effects.map((e) => ({ ...e, id: uid(), params: { ...e.params } }));
  if (b.grade) c.grade = structuredClone(b.grade);
  if (b.animations) c.animations = structuredClone(b.animations);
  if (b.text && c.text) Object.assign(c.text, b.text);
  if (b.transform) Object.assign(c.transform, b.transform);
  if (b.keyframes) c.keyframes = { ...c.keyframes, ...structuredClone(b.keyframes) };
}

/** Puts a file into an empty place of a template. All clips of that place show it. */
export async function fillPlace(d: Dragged, clip: string): Promise<void> {
  const m = d.kind === "asset" ? await takeAsset(d.id) : d.kind === "media" ? current().media.find((x) => x.id === d.ids[0]) : undefined;
  if (!m) return;
  edit(`Fill with ${m.name}`, (p, seq) => {
    const slot = ops.findClip(ops.sequence(p, seq), clip)?.clip.media;
    return slot ? ops.fillSlot(p, slot, m) : p;
  });
}
/** Swaps the source of the selected clip. */
export function replaceWith(m: Media): void {
  const f = useProject.getState().selection[0];
  if (f) edit(`Replace with ${m.name}`, (p, seq) => ops.replace(p, seq, f, m));
}
export const replaceWithAsset = async (a: Asset) => {
  const m = await takeAsset(a.id);
  if (m) replaceWith(m);
};
export const add = (d: Dragged) => void insert(d).catch(report);
