import type { Ease, Effect, TextStyle } from "@/types/project";
import animations from "../../presets/animations.json";
import effects from "../../presets/effects.json";
import filters from "../../presets/filters.json";
import text from "../../presets/text.json";
import transitions from "../../presets/transitions.json";

export interface Param { key: string; name: string; min: number; max: number; default: number }
export interface AnimationDef { id: string; name: string; category: "in" | "out" | "loop"; duration: number; props: Record<string, unknown> }
export interface ShaderDef { id: string; name: string; category?: string; params: Param[] }
export interface FilterDef { id: string; name: string; values: Record<string, number>; curves?: Record<string, [number, number][]> }
export interface TextPreset { id: string; name: string; category: string; x?: number; y?: number; in?: string; out?: string; loop?: string; scroll?: boolean; effects?: Partial<Effect>[]; text: Partial<TextStyle> }

export const ANIMATIONS = animations as unknown as AnimationDef[];
export const TRANSITIONS = transitions as unknown as ShaderDef[];
export const EFFECTS = effects as unknown as ShaderDef[];
export const FILTERS = filters as unknown as FilterDef[];
export const TEXTS = text as unknown as TextPreset[];

export const effectDef = (id: string) => EFFECTS.find((e) => e.id === id);
export const transitionDef = (id: string) => TRANSITIONS.find((e) => e.id === id);
export const animationDef = (id: string) => ANIMATIONS.find((e) => e.id === id);
export const defaults = (d: ShaderDef | undefined) => Object.fromEntries((d?.params ?? []).map((p) => [p.key, p.default]));

/** Color controls, neutral at 0 */
export const GRADE: { key: string; name: string; group: string; min?: number }[] = [
  { key: "brightness", name: "Brightness", group: "Light" },
  { key: "contrast", name: "Contrast", group: "Light" },
  { key: "exposure", name: "Exposure", group: "Light" },
  { key: "highlights", name: "Highlights", group: "Light" },
  { key: "shadows", name: "Shadows", group: "Light" },
  { key: "gamma", name: "Midtones", group: "Light" },
  { key: "fade", name: "Fade", group: "Light", min: 0 },
  { key: "saturation", name: "Saturation", group: "Color" },
  { key: "vibrance", name: "Vibrance", group: "Color" },
  { key: "temperature", name: "Temperature", group: "Color" },
  { key: "tint", name: "Tint", group: "Color" },
  { key: "hue", name: "Hue", group: "Color" },
  { key: "sepia", name: "Sepia", group: "Color", min: 0 },
  { key: "red", name: "Red", group: "Balance" },
  { key: "green", name: "Green", group: "Balance" },
  { key: "blue", name: "Blue", group: "Balance" },
  { key: "sharpness", name: "Sharpness", group: "Detail" },
  { key: "vignette", name: "Vignette", group: "Detail" },
];

export const EASES: { id: string; name: string }[] = [
  { id: "linear", name: "Linear" },
  { id: "easeIn", name: "Ease in" },
  { id: "easeOut", name: "Ease out" },
  { id: "easeInOut", name: "Ease in and out" },
  { id: "bounce", name: "Bounce" },
  { id: "elastic", name: "Elastic" },
  { id: "step", name: "Step" },
];
export const easeName = (e: Ease) => (typeof e === "string" ? (EASES.find((x) => x.id === e)?.name ?? e) : "Custom curve");
