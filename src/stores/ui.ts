import { create } from "zustand";
import { call } from "@/lib/engine";
import { clamp } from "@/lib/utils";
import { SECOND } from "@/lib/time";
import type { Copied } from "@/timeline/ops";

export type Section = "media" | "audio" | "templates" | "text" | "captions" | "animations" | "transitions" | "effects" | "filters" | "shapes" | "stickers" | "presets" | "packs";
export type Tab = "picture" | "text" | "animate" | "effects" | "color" | "speed" | "audio" | "clip";
export type Tool = "select" | "cut" | "slip" | "slide";
export type Modal = "export" | "settings" | "project" | "shortcuts" | "record" | "saveTemplate" | "useTemplate" | "relink" | "credits" | "exports" | "layout" | "leave" | null;

export interface Layout { left: number; right: number; bottom: number; showLeft: boolean; showRight: boolean; showMixer: boolean; showCurves: boolean }
export const LAYOUTS: { id: string; name: string; layout: Layout }[] = [
  { id: "editing", name: "Editing", layout: { left: 340, right: 312, bottom: 320, showLeft: true, showRight: true, showMixer: false, showCurves: false } },
  { id: "animation", name: "Animation", layout: { left: 300, right: 330, bottom: 430, showLeft: false, showRight: true, showMixer: false, showCurves: true } },
  { id: "audio", name: "Audio", layout: { left: 340, right: 300, bottom: 420, showLeft: true, showRight: true, showMixer: true, showCurves: false } },
  { id: "color", name: "Color", layout: { left: 300, right: 380, bottom: 230, showLeft: false, showRight: true, showMixer: false, showCurves: false } },
  { id: "compact", name: "Small screen", layout: { left: 280, right: 280, bottom: 250, showLeft: true, showRight: false, showMixer: false, showCurves: false } },
];

interface Ui extends Layout {
  section: Section;
  tab: Tab;
  tool: Tool;
  modal: Modal;
  /** What the dialog is about, for example a template */
  subject: string;
  /** Section of the settings to open */
  page: string;
  snapping: boolean;
  /** Pixels per second */
  zoom: number;
  /** First visible moment of the timeline in pixels */
  scroll: number;
  safeAreas: boolean;
  layouts: { id: string; name: string; layout: Layout }[];
  clipboard: Copied | null;
  /** Selected keyframes as `path@time` */
  keys: string[];
  favorites: Set<string>;
  used: string[];
  /** Media that the browser shows in detail */
  media: string[];
  /** Region of the picture that is being chosen, for example to follow it */
  region: { x: number; y: number; w: number; h: number } | null;
}
export const useUi = create<Ui>(() => ({
  ...LAYOUTS[0]!.layout, section: "media", tab: "picture", tool: "select", modal: null, subject: "", page: "general", snapping: true, zoom: 40, scroll: 0, safeAreas: false, layouts: [], clipboard: null, keys: [], favorites: new Set(), used: [], media: [], region: null,
}));

export const show = (modal: Modal, subject = "") => useUi.setState({ modal, subject });
export const openSettings = (page: string) => useUi.setState({ modal: "settings", page });
export const layoutOf = ({ left, right, bottom, showLeft, showRight, showMixer, showCurves }: Ui): Layout => ({ left, right, bottom, showLeft, showRight, showMixer, showCurves });

/** The interface remembers itself. Losing this is harmless, so errors are only logged. */
const remember = (key: string, value: unknown) => void call("stateSet", { key, value }).catch((e: unknown) => console.warn(e));
let timer: ReturnType<typeof setTimeout> | undefined;
export function setLayout(v: Partial<Layout>): void {
  useUi.setState(v);
  clearTimeout(timer);
  timer = setTimeout(() => remember("layout", layoutOf(useUi.getState())), 400);
}
export function setLayouts(layouts: Ui["layouts"]): void {
  useUi.setState({ layouts });
  remember("layouts", layouts);
}
export async function loadUi(): Promise<void> {
  const [layout, layouts, favorites] = await Promise.all([call<Layout | null>("stateGet", { key: "layout" }), call<Ui["layouts"] | null>("stateGet", { key: "layouts" }), call<[string, string][]>("favorites")]);
  useUi.setState({ ...layout, layouts: layouts ?? [], favorites: new Set(favorites.map(([k, id]) => `${k}:${id}`)) });
}
export async function toggleFavorite(kind: string, id: string): Promise<void> {
  const key = `${kind}:${id}`;
  const on = !useUi.getState().favorites.has(key);
  await call("favorite", { kind, id, on });
  useUi.setState((s) => {
    const favorites = new Set(s.favorites);
    if (on) favorites.add(key);
    else favorites.delete(key);
    return { favorites };
  });
}

/** Changes the scale and keeps the moment at `x` pixels where it is. */
export function zoomTo(zoom: number, x: number): void {
  const s = useUi.getState();
  const z = clamp(zoom, 0.5, 2000);
  useUi.setState({ zoom: z, scroll: Math.max(0, ((s.scroll + x) / s.zoom) * z - x) });
}
export const toPx = (t: number, zoom: number) => (t / SECOND) * zoom;
export const toTicks = (px: number, zoom: number) => Math.round((px / zoom) * SECOND);
