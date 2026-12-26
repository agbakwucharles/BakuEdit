/** Small projects that show what a preset does. The engine draws them, so the picture is what the preset really does. */
import { ANIMATIONS, defaults, effectDef, transitionDef } from "@/animations/presets";
import { bytes } from "@/lib/engine";
import { textFromPreset } from "@/lib/insert";
import { useLoaded } from "@/lib/media";
import { SECOND, ticks } from "@/lib/time";
import { newClip, newProject, newTrack } from "@/timeline/ops";
import type { Clip, Project, Sequence, Shape, Ticks, Transform } from "@/types/project";

export type SampleKind = "animation" | "transition" | "effect" | "filter" | "text";
export const FRAMES = 14;

const shape = (s: Partial<Shape>, t: Partial<Transform> = {}): Clip => {
  const c = newClip("shape", "", 10 * SECOND, { shape: { kind: "rectangle", w: 0.3, h: 0.3, fill: "#fff", angle: 90, strokeWidth: 0, radius: 0, sides: 5, ...s } });
  Object.assign(c.transform, t);
  return c;
};
const scene = (id: string, sky: [string, string], sun: string, hills: string[]): Sequence => ({
  id,
  name: id,
  tracks: [
    shape({ w: 1.8, h: 1.02, fill: sky[0], fill2: sky[1] }),
    shape({ kind: "ellipse", w: 0.3, h: 0.3, fill: sun }, { x: 0.18, y: -0.14 }),
    shape({ kind: "triangle", w: 1, h: 0.6, fill: hills[0] }, { x: -0.2, y: 0.25 }),
    shape({ kind: "triangle", w: 1.2, h: 0.5, fill: hills[1] }, { x: 0.24, y: 0.32 }),
    shape({ w: 1.8, h: 0.16, fill: hills[2] }, { y: 0.44 }),
  ].map((c) => ({ ...newTrack("overlay", ""), clips: [c] })),
});
const DAY = scene("day", ["#3f7fd0", "#ffc98a"], "#fff1b8", ["#3b5d7a", "#2c4760", "#1d2f3f"]);
const DUSK = scene("dusk", ["#2a1550", "#e0567a"], "#ffd0a0", ["#4a2560", "#311845", "#1c0d2b"]);

function board(tracks: Clip[][]): Project {
  const p = newProject("preview", { width: 640, height: 360, background: "#17171a" });
  return { ...p, sequences: [{ id: p.root, name: "", tracks: tracks.map((clips) => ({ ...newTrack("video", ""), clips })) }, DAY, DUSK] };
}
const inner = (sequence: string, duration: Ticks, more: Partial<Clip> = {}) => newClip("sequence", "", duration, { sequence, ...more });
const even = (n: number, d: Ticks) => Array.from({ length: n }, (_, i) => Math.round((d * (i + 0.5)) / n));

function sample(kind: SampleKind, id: string): { p: Project; times: Ticks[] } {
  switch (kind) {
    case "animation": {
      const a = ANIMATIONS.find((x) => x.id === id)!;
      const d = ticks(Math.min(a.duration, 4));
      const c = inner("day", a.category === "loop" ? d : Math.round(d * 1.6), { animations: { [a.category]: { preset: id, duration: d, intensity: 1, direction: 0, repeat: 0 } } });
      c.transform.scale = 0.62;
      return { p: board([[c]]), times: even(FRAMES, c.duration) };
    }
    case "transition": {
      const b = inner("dusk", SECOND, { start: SECOND, transitionIn: { kind: id, duration: SECOND, ease: "easeInOut", params: defaults(transitionDef(id)) } });
      return { p: board([[inner("day", SECOND), b]]), times: even(FRAMES, 1.3 * SECOND).map((t) => Math.round(t + 0.35 * SECOND)) };
    }
    case "effect": {
      const c = inner("day", 2 * SECOND, { effects: [{ id: "e", kind: id, enabled: true, params: defaults(effectDef(id)) }] });
      return { p: board([[c]]), times: even(FRAMES, 1.2 * SECOND) };
    }
    case "filter":
      return { p: board([[inner("day", SECOND, { grade: { values: {}, lutAmount: 1, filterAmount: 1, filter: id } })]]), times: [0] };
    case "text": {
      const p = board([]);
      const c = textFromPreset({ ...p, settings: { ...p.settings, width: 1920, height: 1080 } }, id);
      if (c.keyframes?.y) return { p: { ...board([[c]]) }, times: even(FRAMES, c.duration) };
      // Small letters would not be readable in a tile.
      c.transform.scale = Math.min(2.4, 0.11 / c.text!.size, 0.95 / Math.max(0.3, c.text!.width));
      c.transform.x = 0;
      c.transform.y = 0;
      c.duration = Math.round(2.4 * SECOND);
      return { p: board([[c]]), times: even(FRAMES, c.duration) };
    }
  }
}
const all = new Map<string, Promise<string>>();
let lane: Promise<unknown> = Promise.resolve();
const draw = (key: string): Promise<string> => {
  let r = all.get(key);
  if (!r) {
    const [kind, id] = key.split(":") as [SampleKind, string];
    // One after the other, so that the preview of the project keeps the graphics card.
    r = lane.then(async () => {
      const { p, times } = sample(kind, id);
      return URL.createObjectURL(new Blob([await bytes("sheet", { project: p, sequence: p.root, times, ...(kind === "text" ? { width: 256, height: 144 } : { width: 160, height: 90 }) })], { type: "image/png" }));
    });
    lane = r.catch(() => undefined);
    r.catch(() => all.delete(key));
    all.set(key, r);
  }
  return r;
};
export const useSample = (kind: SampleKind, id: string, on: boolean) => useLoaded(draw, on ? `${kind}:${id}` : undefined, `${kind}:${id}`).value;
export const framesOf = (kind: SampleKind) => (kind === "filter" ? 1 : FRAMES);
