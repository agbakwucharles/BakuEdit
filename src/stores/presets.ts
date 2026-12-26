import { create } from "zustand";
import { call } from "@/lib/engine";
import { uid } from "@/lib/utils";
import type { Animations, Clip, Effect, Grade, TextStyle, Transform } from "@/types/project";

/** What a preset of the user can hold */
export interface Body { effects?: Effect[]; grade?: Grade; text?: Partial<TextStyle>; animations?: Animations; keyframes?: Clip["keyframes"]; transform?: Partial<Transform>; export?: Record<string, unknown> }
export interface Preset { id: string; kind: "look" | "text" | "animation" | "export"; name: string; body: Body; /** Set when it came with a pack */ pack?: string }
export const usePresets = create<{ list: Preset[] }>(() => ({ list: [] }));

export const loadPresets = async () => usePresets.setState({ list: await call<Preset[]>("presets") });
export async function savePreset(kind: Preset["kind"], name: string, body: Body, id: string = uid()): Promise<void> {
  await call("presetSave", { id, kind, name, body });
  await loadPresets();
}
export async function removePreset(id: string): Promise<void> {
  await call("presetRemove", { id });
  await loadPresets();
}
