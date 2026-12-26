import { create } from "zustand";
import { call } from "@/lib/engine";
import { report } from "@/stores/toasts";
import type { Rate } from "@/types/project";

export interface Settings {
  // Read by the engine
  ffmpegDir: string;
  whisperPath: string;
  libraryDir: string;
  modelsDir: string;
  cacheDir: string;
  cacheLimit: number;
  workers: number;
  memoryMb: number;
  gpu: "" | "saving" | "software";
  // Interface
  theme: "dark" | "light" | "system";
  textScale: number;
  contrast: boolean;
  calm: boolean;
  defaultSize: [number, number];
  defaultFps: Rate;
  previewHeight: number;
  previewHardware: boolean;
  autoProxy: boolean;
  proxyHeight: number;
  proxyAbove: number;
  autosave: number;
  outputDevice: string;
  inputDevice: string;
  volume: number;
  catalogUrl: string;
  confirmDownloads: number;
  exportHardware: boolean;
  exportFormat: string;
  captionLanguage: string;
  captionModel: string;
  shortcuts: Record<string, string>;
}
/** Only set in builds that come with a reachable library */
export const CATALOG = (import.meta.env.VITE_CATALOG_URL as string | undefined) ?? "";
export const DEFAULTS: Settings = {
  ffmpegDir: "", whisperPath: "", libraryDir: "", modelsDir: "", cacheDir: "", cacheLimit: 20, workers: 0, memoryMb: 0, gpu: "",
  theme: "dark", textScale: 1, contrast: false, calm: false, defaultSize: [1920, 1080], defaultFps: { num: 30, den: 1 }, previewHeight: 540, previewHardware: false, autoProxy: false, proxyHeight: 540, proxyAbove: 1440,
  autosave: 60, outputDevice: "", inputDevice: "", volume: 1, catalogUrl: CATALOG, confirmDownloads: 50, exportHardware: false, exportFormat: "mp4", captionLanguage: "auto", captionModel: "whisper-base", shortcuts: {},
};
export const useSettings = create<Settings>(() => DEFAULTS);

export async function loadSettings(): Promise<void> {
  useSettings.setState({ ...DEFAULTS, ...(await call<Partial<Settings> | null>("settingsGet")) });
}
let queue = Promise.resolve();
/** Applies a change at once and takes it back if the engine refuses it. */
export function setSettings(v: Partial<Settings>): Promise<void> {
  const old = useSettings.getState();
  useSettings.setState(v);
  const value = useSettings.getState();
  queue = queue.then(() => call("settingsSet", { value })).then(
    () => undefined,
    (e: unknown) => {
      useSettings.setState(Object.fromEntries(Object.keys(v).map((k) => [k, old[k as keyof Settings]])));
      report(e);
    },
  );
  return queue;
}
