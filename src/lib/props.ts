/** One way to read and change every value of a clip, whether it is fixed or has keyframes. Paths are those of the engine. */
import { keyframes } from "@/animations/evaluate";
import { effectDef } from "@/animations/presets";
import type { Clip, Ease, Keyframe, Ticks } from "@/types/project";

const AUDIO = ["volume", "gainDb", "pan"];
export function fixed(c: Clip, path: string): number {
  const [a, b, k] = path.split(".");
  if (a === "fx") {
    const e = c.effects?.find((x) => x.id === b);
    return e?.params[k!] ?? effectDef(e?.kind ?? "")?.params.find((p) => p.key === k)?.default ?? 0;
  }
  if (a === "grade") return b === "filter" ? (c.grade?.filterAmount ?? 1) : b === "lut" ? (c.grade?.lutAmount ?? 1) : (c.grade?.values[b!] ?? 0);
  if (a === "mask") return Number(c.masks?.find((m) => m.id === b)?.[k as "x"] ?? 0);
  if (a === "chroma") return c.chroma?.similarity ?? 0;
  if (a === "blur") return 0;
  if (AUDIO.includes(path)) return c.audio[path as "volume"];
  return c.transform[path as "x"];
}
function setFixed(c: Clip, path: string, v: number): void {
  const [a, b, k] = path.split(".");
  if (a === "fx") {
    const e = c.effects?.find((x) => x.id === b);
    if (e) e.params[k!] = v;
  } else if (a === "grade") {
    c.grade ??= { values: {}, lutAmount: 1, filterAmount: 1 };
    if (b === "filter") c.grade.filterAmount = v;
    else if (b === "lut") c.grade.lutAmount = v;
    else if (v) c.grade.values[b!] = v;
    else delete c.grade.values[b!];
  } else if (a === "mask") {
    const m = c.masks?.find((x) => x.id === b);
    if (m) m[k as "x"] = v;
  } else if (a === "chroma") {
    if (c.chroma) c.chroma.similarity = v;
  } else if (AUDIO.includes(path)) c.audio[path as "volume"] = v;
  else if (a !== "blur") c.transform[path as "x"] = v;
}
export const keysAt = (c: Clip, path: string): Keyframe[] => c.keyframes?.[path] ?? [];
export const read = (c: Clip, path: string, t: Ticks): number => keyframes(c.keyframes?.[path], t) ?? fixed(c, path);

export function putKey(c: Clip, path: string, t: Ticks, v: number, e: Ease = "easeInOut"): void {
  const l = [...keysAt(c, path)];
  const i = l.findIndex((k) => k.t >= t);
  if (i >= 0 && l[i]!.t === t) l[i] = { ...l[i]!, v };
  else l.splice(i < 0 ? l.length : i, 0, { t, v, e: l[(i < 0 ? l.length : i) - 1]?.e ?? e });
  c.keyframes = { ...c.keyframes, [path]: l };
}
export function dropKeys(c: Clip, path: string, times?: Ticks[]): void {
  const left = times ? keysAt(c, path).filter((k) => !times.includes(k.t)) : [];
  if (!c.keyframes) return;
  if (left.length) c.keyframes[path] = left;
  else {
    delete c.keyframes[path];
    if (!Object.keys(c.keyframes).length) delete c.keyframes;
  }
}
/** Writes a value. A value with keyframes gets one at this moment. `t` counts from the start of the clip. */
export function write(c: Clip, path: string, v: number, t: Ticks): void {
  if (keysAt(c, path).length) putKey(c, path, t, v);
  else setFixed(c, path, v);
}
/** Adds or removes a keyframe at this moment. The last one leaves its value behind. */
export function toggleKey(c: Clip, path: string, t: Ticks): void {
  const v = read(c, path, t);
  if (keysAt(c, path).some((k) => k.t === t)) {
    dropKeys(c, path, [t]);
    if (!keysAt(c, path).length) setFixed(c, path, v);
  } else putKey(c, path, t, v);
}
/** Removes all keyframes of a value and keeps what it was at this moment. */
export function flatten(c: Clip, path: string, t: Ticks): void {
  const v = read(c, path, t);
  dropKeys(c, path);
  setFixed(c, path, v);
}

const NAMES: Record<string, string> = { x: "Position X", y: "Position Y", scale: "Scale", scaleX: "Width", scaleY: "Height", rotation: "Rotation", opacity: "Opacity", anchorX: "Anchor X", anchorY: "Anchor Y", cropL: "Crop left", cropT: "Crop top", cropR: "Crop right", cropB: "Crop bottom", blur: "Blur", volume: "Volume", gainDb: "Gain", pan: "Balance" };
export function pathName(c: Clip, path: string): string {
  const [a, b, k] = path.split(".");
  if (a === "fx") {
    const d = effectDef(c.effects?.find((x) => x.id === b)?.kind ?? "");
    return `${d?.name ?? "Effect"}: ${d?.params.find((p) => p.key === k)?.name ?? k}`;
  }
  if (a === "grade") return b === "filter" ? "Filter strength" : b === "lut" ? "Color table strength" : `Color: ${b}`;
  if (a === "mask") return `Mask: ${k}`;
  if (a === "chroma") return "Key: similarity";
  return NAMES[path] ?? path;
}
