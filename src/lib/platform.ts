/** File dialogs, files dropped from other programs, and links. Everything here is started by the user. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { desktop } from "@/lib/engine";
import { extension, isMac } from "@/lib/utils";

export interface Filter { name: string; extensions: string[] }
interface Wish { title: string; filters?: Filter[]; multiple?: boolean; directory?: boolean; name?: string }
declare global {
  interface Window {
    /** Set by the end-to-end test, which cannot use the dialogs of the system */
    pick?: (kind: "open" | "save", wish: Wish) => string[] | null;
  }
}
const ask = (kind: "open" | "save", wish: Wish): string[] | null => {
  if (window.pick) return window.pick(kind, wish);
  const s = window.prompt(`${wish.title} (full path)`, wish.name ?? "");
  return s ? [s] : null;
};

export async function pickFiles(title: string, filters?: Filter[], multiple = false): Promise<string[]> {
  if (!desktop) return ask("open", { title, filters, multiple }) ?? [];
  const r = await open({ title, filters, multiple });
  return r === null ? [] : Array.isArray(r) ? r : [r];
}
export async function pickFolder(title: string): Promise<string | undefined> {
  if (!desktop) return ask("open", { title, directory: true })?.[0];
  return (await open({ title, directory: true })) ?? undefined;
}
export async function pickSave(title: string, name: string, filter: Filter): Promise<string | undefined> {
  const p = desktop ? await save({ title, defaultPath: name, filters: [filter] }) : ask("save", { title, name, filters: [filter] })?.[0];
  if (!p) return undefined;
  return filter.extensions.includes(extension(p)) ? p : `${p}.${filter.extensions[0]}`;
}
export const reveal = async (path: string) => (desktop ? revealItemInDir(path) : undefined);
export const launch = async (path: string) => (desktop ? invoke("open_media", { path }) : undefined);
export const browse = async (url: string) => (desktop ? openUrl(url) : void window.open(url, "_blank", "noopener"));

/** Files from the desktop, with the position in the page */
export function onFiles(over: (x: number, y: number) => void, drop: (paths: string[], x: number, y: number) => void, leave: () => void): () => void {
  if (!desktop) return () => undefined;
  const off = getCurrentWebview().onDragDropEvent(({ payload: p }) => {
    if (p.type === "leave") return leave();
    // macOS already reports logical pixels.
    const k = isMac ? 1 : window.devicePixelRatio;
    const [x, y] = [p.position.x / k, p.position.y / k];
    if (p.type === "drop") drop(p.paths, x, y);
    else over(x, y);
  });
  return () => void off.then((f) => f());
}
/** Files that were opened with BakuEdit from outside, also those from before the window was there */
export function onOpened(open: (paths: string[]) => void): () => void {
  if (!desktop) return () => undefined;
  const take = () => invoke<string[]>("opened_files").then((f) => f.length && open(f));
  const off = listen("opened-files", () => void take());
  void off.then(take);
  return () => void off.then((f) => f());
}
/** Lets the shell know, so that quitting from the Dock asks as well */
export const setUnsaved = (yes: boolean) => {
  if (desktop) void invoke("unsaved", { yes }).catch(() => undefined);
};
/** `ask` returns false to keep the window open. */
export function onClose(ask: () => boolean): () => void {
  if (!desktop) return () => undefined;
  const off = getCurrentWindow().onCloseRequested((e) => {
    if (!ask()) e.preventDefault();
  });
  return () => void off.then((f) => f());
}
export const closeWindow = () => (desktop ? getCurrentWindow().destroy() : Promise.resolve());
export const setTitle = (t: string) => {
  document.title = t;
  if (desktop) void getCurrentWindow().setTitle(t).catch(() => undefined);
};
export const setFullscreen = async (on: boolean) => {
  if (desktop) await getCurrentWindow().setFullscreen(on).catch(() => undefined);
};
