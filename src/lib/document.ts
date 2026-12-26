/** Opening, saving and importing: everything between the project in memory and files. */
import { call } from "@/lib/engine";
import { type Filter, pickFiles, pickFolder, pickSave, reveal, setTitle, setUnsaved } from "@/lib/platform";
import { extension, fileName, plural, safeName } from "@/lib/utils";
import { job } from "@/stores/jobs";
import { addMedia, closeDocument, current, edit, here, isDirty, markSaved, openDocument, relink, setMedia, synced, useProject } from "@/stores/project";
import { configure, pause, seek, usePlayer } from "@/stores/player";
import { loadLibrary } from "@/stores/library";
import { useSettings } from "@/stores/settings";
import { attempt, report, toast } from "@/stores/toasts";
import { show, useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Media, Project } from "@/types/project";

export const PROJECT: Filter = { name: "BakuEdit project", extensions: ["bakuedit"] };
export const ARCHIVE: Filter = { name: "Project archive", extensions: ["bakuarchive"] };
export const TEMPLATE: Filter = { name: "BakuEdit template", extensions: ["bakutemplate"] };
export const PACK: Filter = { name: "Asset pack", extensions: ["bakupack"] };
export const CAPTIONS: Filter = { name: "Subtitles", extensions: ["srt", "vtt"] };
export const LUT: Filter = { name: "Color table", extensions: ["cube"] };

export interface Info {
  version: string; os: string; arch: string; tools: { ffmpeg: string | null; ffprobe: string | null; version?: string } | null; gpu: { name: string; backend: string; software: boolean; maxSize: number } | null; gpuError: string | null;
  whisper: string | null; cores: number; data: string; cache: string; formats: { video: string[]; audio: string[]; image: string[] };
}
export interface Recent { path: string; id: string; name: string; opened: number; exists: boolean; info: { duration?: number; width?: number; height?: number } }

/** Runs `f` when nothing would be lost, or after the user has decided. */
let after: (() => void) | undefined;
export function guard(f: () => void): void {
  if (!isDirty(useProject.getState())) return f();
  after = f;
  show("leave");
}
export async function decide(what: "save" | "discard"): Promise<void> {
  if (what === "save") {
    if (!(await saveProject())) return;
  } else await call("projectDiscard", { id: current().id }).catch(report);
  show(null);
  const f = after;
  after = undefined;
  // Discarding means that the document counts as clean.
  useProject.setState((s) => ({ saved: s.project }));
  f?.();
}

function begin(p: Project, o?: Parameters<typeof openDocument>[1]): void {
  usePlayer.setState({ time: 0, playing: false });
  useUi.setState({ scroll: 0, keys: [], modal: null, media: [] });
  openDocument(p, o);
  void configure();
  seek(0);
}
export function newProject(name = "Untitled", settings?: Partial<Project["settings"]>): void {
  const s = useSettings.getState();
  const p = ops.newProject(name, { width: s.defaultSize[0], height: s.defaultSize[1], fps: s.defaultFps, ...settings });
  begin(p);
}
export const beginWith = (p: Project) => begin(p, { dirty: true });
export async function openProject(path?: string): Promise<void> {
  const file = path ?? (await pickFiles("Open a project", [{ name: "BakuEdit", extensions: [...PROJECT.extensions, ...ARCHIVE.extensions] }]))[0];
  if (!file) return;
  if (extension(file) === "bakuarchive") return unpack(file);
  const o = await call<{ path: string; project: Project; missing: string[]; changed: string[] }>("projectOpen", { path: file });
  begin(o.project, { file: o.path, missing: o.missing, changed: o.changed });
  if (o.missing.length) show("relink");
  else if (o.changed.length) toast(`${plural(o.changed.length, "file has", "files have")} changed since the project was saved.`, "warn");
}
/** Opens what the last automatic save kept. It still has to be saved. */
export async function recoverProject(id: string): Promise<void> {
  const o = await call<{ path: string; project: Project; missing: string[]; changed: string[] }>("projectRecover", { id });
  begin(o.project, { file: o.path || null, missing: o.missing, changed: o.changed, dirty: true });
  if (o.missing.length) show("relink");
}
/** Goes back to an earlier version of the open project. The file changes with the next save. */
export async function openBackup(path: string): Promise<void> {
  const { file } = useProject.getState();
  const o = await call<{ project: Project; missing: string[]; changed: string[] }>("projectOpen", { path });
  await call("projectForget", { path });
  begin(o.project, { file, missing: o.missing, changed: o.changed, dirty: true });
}
async function unpack(path: string): Promise<void> {
  const folder = await pickFolder("Folder for the unpacked project");
  if (folder) await openProject(await job<string>("projectUnarchive", { path, folder }));
}
export async function saveProject(as = false): Promise<boolean> {
  const { project, file } = useProject.getState();
  if (!project) return false;
  let path = as ? null : file;
  path ??= (await pickSave("Save the project", `${safeName(project.name)}.bakuedit`, PROJECT)) ?? null;
  if (!path) return false;
  // A project that was never named takes the name of its file.
  const named = !file && project.name === "Untitled" ? { ...project, name: fileName(path).replace(/\.bakuedit$/, "") } : project;
  if (named !== project) useProject.setState({ project: named });
  try {
    const done = await call<Project>("projectSave", { project: named, path });
    markSaved(named, done, path);
    return true;
  } catch (e) {
    report(e);
    return false;
  }
}
export async function archiveProject(): Promise<void> {
  const p = current();
  const path = await pickSave("Pack the project with its media", `${safeName(p.name)}.bakuarchive`, ARCHIVE);
  if (!path) return;
  const r = await job<{ files: number; restricted: string[] }>("projectArchive", { project: p, path });
  toast(`Packed ${plural(r.files, "file")}.${r.restricted.length ? ` Left out, because their license does not allow passing them on: ${r.restricted.join(", ")}.` : ""}`, r.restricted.length ? "warn" : "ok", { label: "Show", run: () => attempt(() => reveal(path)) });
}
export async function duplicateProject(): Promise<void> {
  const p = current();
  const now = new Date().toISOString();
  begin({ ...p, id: crypto.randomUUID().replaceAll("-", "").slice(0, 16), name: `${p.name} copy`, createdAt: now, modifiedAt: now }, { dirty: true });
}
export function leaveProject(): void {
  pause();
  closeDocument();
}

/** Protects work that is not saved yet. The file of the user is never touched by this. */
export function startAutosave(): () => void {
  let last: Project | null = null;
  const run = () => {
    const s = useProject.getState();
    if (!s.project || !isDirty(s) || s.project === last) return;
    last = s.project;
    call("projectAutosave", { project: s.project, path: s.file }).catch((e: unknown) => {
      last = null;
      report(e);
    });
  };
  let timer = setInterval(run, Math.max(10, useSettings.getState().autosave) * 1000);
  const off = useSettings.subscribe((s, o) => {
    if (s.autosave === o.autosave) return;
    clearInterval(timer);
    timer = setInterval(run, Math.max(10, s.autosave) * 1000);
  });
  const hidden = () => document.visibilityState === "hidden" && run();
  document.addEventListener("visibilitychange", hidden);
  window.addEventListener("blur", run);
  return () => {
    off();
    clearInterval(timer);
    document.removeEventListener("visibilitychange", hidden);
    window.removeEventListener("blur", run);
  };
}
export const startTitle = () =>
  useProject.subscribe((s, o) => {
    if (s.project === o.project && s.saved === o.saved) return;
    if (isDirty(s) !== isDirty(o)) setUnsaved(isDirty(s));
    setTitle(s.project ? `${isDirty(s) ? "• " : ""}${s.project.name} — BakuEdit` : "BakuEdit");
  });

// Media

let formats: Info["formats"] | undefined;
const mediaFilter = async (): Promise<Filter> => {
  formats ??= (await call<Info>("info")).formats;
  return { name: "Media", extensions: [...formats.video, ...formats.audio, ...formats.image] };
};
/** Reads files and adds them to the project. */
export async function importFiles(paths: string[]): Promise<Media[]> {
  if (!paths.length) return [];
  const r = await call<{ path: string; media?: Media; error?: string }[]>("import", { paths });
  const bad = r.filter((x) => x.error);
  if (bad.length) toast(bad.length === 1 ? `${fileName(bad[0]!.path)}: ${bad[0]!.error}` : `${bad.length} files could not be read. ${fileName(bad[0]!.path)}: ${bad[0]!.error}`, "bad");
  if (!r.length) toast("There are no supported files in this folder.", "warn");
  const list = addMedia(r.flatMap((x) => (x.media ? [x.media] : [])));
  const s = useSettings.getState();
  if (s.autoProxy) for (const m of list) if (m.kind === "video" && m.height > s.proxyAbove && !m.proxy && !m.hasAlpha) attempt(() => makeProxy(m));
  return list;
}
export async function pickMedia(): Promise<Media[]> {
  return importFiles(await pickFiles("Import media", [await mediaFilter()], true));
}
export async function pickMediaFolder(): Promise<Media[]> {
  const f = await pickFolder("Import a folder");
  return f ? importFiles([f]) : [];
}
export async function makeProxy(m: Media): Promise<void> {
  setMedia(m.id, { proxy: await job<string>("proxy", { media: m, height: useSettings.getState().proxyHeight }) });
}
/** Files from the desktop: media, but also projects, templates, packs, subtitles and color tables */
export async function receive(paths: string[]): Promise<Media[]> {
  const of = (...e: string[]) => paths.filter((p) => e.includes(extension(p)));
  for (const path of of("bakupack")) {
    const r = await job<{ name: string; assets: number }>("packInstall", { path });
    await loadLibrary();
    toast(`Installed ${r.name} with ${plural(r.assets, "asset")}.`, "ok");
  }
  for (const path of of("bakutemplate")) {
    await call("templateInstall", { path });
    toast(`Added the template ${fileName(path)}.`, "ok");
    window.dispatchEvent(new Event("templates"));
  }
  const project = of("bakuedit", "bakuarchive")[0];
  if (project) guard(() => attempt(() => openProject(project)));
  if (!useProject.getState().project) {
    const media = paths.filter((p) => !["bakupack", "bakutemplate", "bakuedit", "bakuarchive"].includes(extension(p)));
    if (!media.length || project) return [];
    newProject();
  }
  for (const path of of("srt", "vtt")) await importCaptions(path);
  const lut = of("cube")[0];
  if (lut) {
    const { selection } = useProject.getState();
    if (!selection.length) toast("Select a clip first, then drop the color table.", "warn");
    else edit("Color table", (p, seq) => ops.update(p, seq, selection, (c) => void (c.grade = { ...(c.grade ?? NEUTRAL), lut })));
  }
  return importFiles(paths.filter((p) => !["bakupack", "bakutemplate", "bakuedit", "bakuarchive", "srt", "vtt", "cube"].includes(extension(p))));
}
export const NEUTRAL = { values: {}, lutAmount: 1, filterAmount: 1 };

export interface Cue { start: number; end: number; text: string; words: number[] }
export async function importCaptions(path?: string): Promise<void> {
  const file = path ?? (await pickFiles("Import subtitles", [CAPTIONS]))[0];
  if (!file) return;
  const cues = await call<Cue[]>("captionsRead", { path: file });
  addCaptions(cues, `Subtitles from ${fileName(file)}`);
}
/** Puts captions on a track of their own. Times count from the start of the sequence. */
export function addCaptions(cues: Cue[], label: string): void {
  if (!cues.length) return toast("There are no captions in it.", "warn");
  edit(label, (p, seq) => {
    const tall = p.settings.height > p.settings.width;
    const with1 = ops.addTrack(p, seq, "caption");
    const track = ops.sequence(with1, seq).tracks.filter((t) => t.kind === "caption").pop()!;
    let end = 0;
    const clips = cues.flatMap((c) => {
      const start = Math.max(end, c.start);
      if (c.end <= start) return [];
      end = c.end;
      return [ops.newClip("caption", c.text.slice(0, 40), c.end - start, { start, text: ops.captionStyle(c.text, tall, c.words), transform: { ...ops.newClip("caption", "", 1).transform, y: tall ? 0.24 : 0.36 } })];
    });
    return ops.setTrack(with1, seq, track.id, { clips });
  });
}
export async function exportCaptions(): Promise<void> {
  const { s, p } = here();
  const cues = s.tracks.filter((t) => t.kind === "caption" && !t.hidden).flatMap((t) => t.clips).filter((c) => c.text && !c.disabled).map((c) => ({ start: c.start, end: ops.end(c), text: c.text!.content, words: [] })).sort((a, b) => a.start - b.start);
  if (!cues.length) return toast("The timeline has no captions.", "warn");
  const path = await pickSave("Save subtitles", `${safeName(p.name)}.srt`, CAPTIONS);
  if (!path) return;
  await call("captionsWrite", { path, cues });
  toast(`Wrote ${plural(cues.length, "caption")}.`, "ok");
}

/** Saves the picture under the playhead. */
export async function saveStill(): Promise<void> {
  const { p, seq } = here();
  const path = await pickSave("Save the current picture", `${safeName(p.name)}.png`, { name: "PNG picture", extensions: ["png"] });
  if (!path) return;
  await synced();
  await call("still", { project: p, sequence: seq, time: usePlayer.getState().time, path });
  toast("Saved the picture.", "ok", { label: "Show", run: () => attempt(() => reveal(path)) });
}
/** Looks for all missing files below a folder. */
export async function findMissing(folder: string): Promise<number> {
  const { project, missing, changed } = useProject.getState();
  if (!project) return 0;
  const want = project.media.filter((m) => missing.includes(m.id) || changed.includes(m.id));
  const found = await job<[string, string][]>("projectRelink", { media: want, folder });
  if (!found.length) return 0;
  const media = await call<{ media?: Media }[]>("import", { paths: found.map((f) => f[1]) });
  relink(found.flatMap(([id], i) => (media[i]?.media ? [[id, media[i].media] as [string, Media]] : [])));
  return found.length;
}
export async function replaceFile(id: string): Promise<void> {
  const path = (await pickFiles("Choose the file", [await mediaFilter()]))[0];
  if (!path) return;
  const [r] = await call<{ media?: Media; error?: string }[]>("import", { paths: [path] });
  if (r?.media) relink([[id, r.media]]);
  else toast(r?.error ?? "The file cannot be read.", "bad");
}
