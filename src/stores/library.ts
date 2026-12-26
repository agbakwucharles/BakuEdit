import { create } from "zustand";
import { call } from "@/lib/engine";
import { bytes as size } from "@/lib/utils";
import { askYes } from "@/stores/ask";
import { isCancelled, job } from "@/stores/jobs";
import { addMedia } from "@/stores/project";
import { loadPresets } from "@/stores/presets";
import { useSettings } from "@/stores/settings";
import { report, toast } from "@/stores/toasts";
import type { Media } from "@/types/project";

export interface License { id: string; url: string; commercial: boolean; redistribution: boolean; attribution: string }
export interface Asset {
  id: string; name: string; kind: "music" | "sfx" | "ambience" | "transition" | "lut" | "preset"; category: string; moods: string[]; tags: string[]; instruments: string[]; bpm: number | null; key: string | null; duration: number;
  format: string; size: number; sha256: string; file: string; author: string; source: string; license: License; pack: string; preview: number[]; loudness: number | null;
  path: string | null; remote: string | null;
}
export interface Pack { id: string; name: string; version: string; description: string; author: string; size: number; assetIds: string[]; installed: string | null; update: boolean; remote: string | null; bytes: number }
interface Library {
  assets: Asset[];
  packs: Pack[];
  catalog: string | null;
  fetched: number | null;
  ready: boolean;
  /** Running downloads: asset or pack to job */
  loading: Record<string, number>;
  /** What is being listened to */
  playing: { id: string; path: string; time: number; duration: number } | null;
  recent: string[];
}
export const useLibrary = create<Library>(() => ({ assets: [], packs: [], catalog: null, fetched: null, ready: false, loading: {}, playing: null, recent: [] }));

export async function loadLibrary(): Promise<void> {
  const [l, recent] = await Promise.all([call<Pick<Library, "assets" | "packs" | "catalog" | "fetched">>("libraryList"), call<string[]>("used", { kind: "asset" })]);
  useLibrary.setState({ ...l, recent, ready: true });
  // Packs can contain presets.
  await loadPresets();
}
/** Loads the list of the online library. Only on request. */
export async function fetchCatalog(): Promise<void> {
  const url = useSettings.getState().catalogUrl.trim();
  if (!url) return toast("No online library is set. Enter its address in the settings under Library.", "warn");
  try {
    const n = await job<number>("libraryFetch", { url });
    await loadLibrary();
    toast(`The online library lists ${n} assets.`, "ok");
  } catch (e) {
    report(e);
  }
}
async function fetch(key: string, bytes: number, cmd: string): Promise<boolean> {
  const limit = useSettings.getState().confirmDownloads;
  if (limit && bytes > limit * 1e6 && !(await askYes(`Download ${size(bytes)}?`, "The file is checked and then stays on this computer.", "Download"))) return false;
  const set = (id?: number) => useLibrary.setState((s) => ({ loading: id === undefined ? Object.fromEntries(Object.entries(s.loading).filter(([k]) => k !== key)) : { ...s.loading, [key]: id } }));
  try {
    await job(cmd, { id: key.slice(key.indexOf(":") + 1) }, set);
    await loadLibrary();
    return true;
  } catch (e) {
    if (isCancelled(e)) toast("Paused. The part that was downloaded is kept, and the next try continues there.");
    else report(e);
    return false;
  } finally {
    set();
  }
}
export const downloadAsset = (a: Asset) => fetch(`asset:${a.id}`, a.size, "libraryDownload");
export const downloadPack = (p: Pack) => fetch(`pack:${p.id}`, p.size, "packDownload");

/** The asset as media of the project. Downloads it first when needed. */
export async function takeAsset(id: string): Promise<Media | undefined> {
  const a = useLibrary.getState().assets.find((x) => x.id === id);
  if (a && !a.path && !(await downloadAsset(a))) return undefined;
  const m = await call<Media>("libraryMedia", { id });
  useLibrary.setState((s) => ({ recent: [id, ...s.recent.filter((x) => x !== id)] }));
  return addMedia([m])[0];
}

/** The file of a color table from a pack */
export async function takeLut(a: Asset): Promise<string | undefined> {
  if (!a.path && !(await downloadAsset(a))) return undefined;
  return useLibrary.getState().assets.find((x) => x.id === a.id)?.path ?? undefined;
}

let clock: ReturnType<typeof setInterval> | undefined;
export async function audition(id: string, path?: string | null, from = 0): Promise<void> {
  try {
    const file = path ?? (await job<string>("libraryPreview", { id }));
    await call("audition", { path: file, from });
    clearInterval(clock);
    const look = async () => {
      const s = await call<{ time: number; duration: number } | null>("auditionStatus").catch(() => null);
      if (!s) clearInterval(clock);
      useLibrary.setState((x) => ({ playing: s && x.playing?.id === id ? { ...x.playing, time: s.time / 705_600_000, duration: s.duration / 705_600_000 } : s ? x.playing : null }));
    };
    useLibrary.setState({ playing: { id, path: file, time: from, duration: 0 } });
    clock = setInterval(() => void look(), 120);
  } catch (e) {
    report(e);
  }
}
export function hush(): void {
  clearInterval(clock);
  if (!useLibrary.getState().playing) return;
  useLibrary.setState({ playing: null });
  void call("auditionStop").catch(report);
}
