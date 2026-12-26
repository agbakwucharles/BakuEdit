/** Everything that has a shortcut. Menus and the list of shortcuts read the same table. */
import { archiveProject, guard, importCaptions, newProject, openProject, pickMedia, saveProject, saveStill } from "@/lib/document";
import { frame } from "@/lib/time";
import { isMac, uid } from "@/lib/utils";
import { pause, play, seek, setLoop, setPlain, setRate, step, stop, toggle, usePlayer } from "@/stores/player";
import { edit, here, redo, select, undo, useProject } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { attempt } from "@/stores/toasts";
import { setLayout, show, toPx, useUi, zoomTo } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Ticks } from "@/types/project";

export interface Command { id: string; name: string; group: "Playback" | "Editing" | "Timeline" | "Project" | "View"; keys: string; run: () => void; repeat?: boolean; anywhere?: boolean }

const time = () => usePlayer.getState().time;
const sel = () => useProject.getState().selection;
/** Edges and markers, for jumping between them */
function jump(dir: 1 | -1): void {
  const { p, seq } = here();
  const now = time();
  const all = ops.snapPoints(p, seq, new Set());
  const to = dir > 0 ? all.find((t) => t > now) : all.filter((t) => t < now).pop();
  if (to !== undefined) seek(to);
}
/** Clips under the playhead on the tracks of the selection, or all */
const targets = () => (sel().length ? sel() : undefined);
export const copy = () => {
  const { p, seq } = here();
  if (sel().length) useUi.setState({ clipboard: ops.copy(p, seq, sel()) });
};
export const cut = () => {
  copy();
  edit("Cut", (p, seq) => ops.remove(p, seq, sel()));
};
export const paste = () => {
  const c = useUi.getState().clipboard;
  if (c) edit("Paste", (p, seq) => ops.paste(p, seq, c, time()));
};
/** Copies the look of a clip onto others: transform, animations, effects, color, sound. */
export const pasteLook = () => {
  const from = useUi.getState().clipboard?.clips[0]?.clip;
  if (!from) return;
  edit("Paste attributes", (p, seq) =>
    ops.update(p, seq, sel(), (c) => {
      const d = structuredClone(from);
      Object.assign(c, { transform: d.transform, animations: d.animations, blend: d.blend, audio: d.audio });
      for (const k of ["effects", "grade", "masks", "chroma", "keyframes", "backdrop"] as const) {
        if (d[k] === undefined) delete c[k];
        else Object.assign(c, { [k]: d[k] });
      }
    }));
};
export const duplicate = () =>
  edit("Duplicate", (p, seq) => {
    const c = ops.copy(p, seq, sel());
    if (!c.clips.length) return p;
    return ops.paste(p, seq, c, Math.max(...c.clips.map((x) => ops.end(x.clip))));
  });
export const split = () => edit("Split", (p, seq) => ops.split(p, seq, targets(), time()));
/** Removes what is before or after the playhead in the selected clips. */
export const trimTo = (edge: "start" | "end") =>
  edit(edge === "start" ? "Trim start" : "Trim end", (p, seq) => {
    const s = ops.sequence(p, seq);
    const now = time();
    const ids = sel().length ? sel() : s.tracks.flatMap((t) => t.clips.map((c) => c.id));
    return ops.clipsOf(s, ids).filter((c) => c.start < now && ops.end(c) > now).reduce((q, c) => {
      const x = ops.findClip(ops.sequence(q, seq), c.id)?.clip;
      return x ? ops.trim(q, seq, c.id, edge, edge === "start" ? now - x.start : now - ops.end(x), true) : q;
    }, p);
  });
export const remove = (ripple: boolean) => {
  const ui = useUi.getState();
  if (ui.keys.length && sel().length === 1) {
    const gone = new Set(ui.keys);
    edit("Delete keyframes", (p, seq) => ops.update(p, seq, sel(), (c) => {
      for (const [path, list] of Object.entries(c.keyframes ?? {})) {
        const left = list.filter((k) => !gone.has(`${path}@${k.t}`));
        if (left.length) c.keyframes![path] = left;
        else delete c.keyframes![path];
      }
    }));
    useUi.setState({ keys: [] });
    return;
  }
  edit(ripple ? "Delete and close the gap" : "Delete", (p, seq) => ops.remove(p, seq, sel(), ripple));
};
export const addMarker = () => edit("Add marker", (p, seq) => ops.setMarker(p, seq, { id: uid(), time: time() }));
export const mark = (edge: "in" | "out" | "clear") =>
  edit("Range", (p, seq) => {
    const s = ops.sequence(p, seq);
    if (edge === "clear") return ops.setRange(p, seq, undefined, undefined);
    const t: Ticks = time();
    return edge === "in" ? ops.setRange(p, seq, t, s.outPoint !== undefined && s.outPoint > t ? s.outPoint : undefined) : ops.setRange(p, seq, s.inPoint !== undefined && s.inPoint < t ? s.inPoint : 0, t);
  });
export const fitTimeline = () => {
  const { s } = here();
  const w = document.querySelector("[data-lanes]")?.clientWidth ?? 800;
  const d = ops.lengthOf(s);
  if (d) useUi.setState({ zoom: ((w - 40) / toPx(d, 1)) || 40, scroll: 0 });
};
const zoomBy = (k: number) => {
  const { zoom, scroll } = useUi.getState();
  zoomTo(zoom * k, Math.max(0, toPx(time(), zoom) - scroll));
};
/** Selects the clip beside or above the selected one. */
function neighbor(dx: number, dy: number): void {
  const { s } = here();
  const now = ops.findClip(s, sel()[0] ?? "");
  if (!now) {
    const first = [...s.tracks].reverse().flatMap((t) => t.clips)[0];
    return first && select([first.id]);
  }
  if (dx) {
    const n = now.track.clips[now.index + dx];
    if (n) select([n.id]);
    return;
  }
  const mid = now.clip.start + now.clip.duration / 2;
  for (let i = s.tracks.indexOf(now.track) + dy; s.tracks[i]; i += dy) {
    const c = [...s.tracks[i]!.clips].sort((a, b) => Math.abs(a.start + a.duration / 2 - mid) - Math.abs(b.start + b.duration / 2 - mid))[0];
    if (c) return select([c.id]);
  }
}
const nudge = (frames: number) => edit("Move", (p, seq) => ops.move(p, seq, sel(), frames * frame(p.settings.fps)), { merge: "nudge" });

export const COMMANDS: Command[] = [
  { id: "play", name: "Play or pause", group: "Playback", keys: "Space", run: toggle },
  { id: "stop", name: "Stop and go to the start", group: "Playback", keys: "Shift+Space", run: stop },
  { id: "back", name: "Play backwards", group: "Playback", keys: "J", run: () => void play(-Math.max(1, usePlayer.getState().rate < 0 ? Math.min(4, -usePlayer.getState().rate * 2) : 1)) },
  { id: "pause", name: "Pause", group: "Playback", keys: "K", run: () => (pause(), setRate(1)) },
  { id: "forward", name: "Play faster", group: "Playback", keys: "L", run: () => void play(usePlayer.getState().playing && usePlayer.getState().rate > 0 ? Math.min(4, usePlayer.getState().rate * 2) : 1) },
  { id: "prevFrame", name: "Previous frame", group: "Playback", keys: "Left", run: () => step(-1), repeat: true },
  { id: "nextFrame", name: "Next frame", group: "Playback", keys: "Right", run: () => step(1), repeat: true },
  { id: "prevTen", name: "Ten frames back", group: "Playback", keys: "Shift+Left", run: () => step(-10), repeat: true },
  { id: "nextTen", name: "Ten frames forward", group: "Playback", keys: "Shift+Right", run: () => step(10), repeat: true },
  { id: "prevEdge", name: "Previous cut or marker", group: "Playback", keys: "Up", run: () => jump(-1), repeat: true },
  { id: "nextEdge", name: "Next cut or marker", group: "Playback", keys: "Down", run: () => jump(1), repeat: true },
  { id: "start", name: "Go to the start", group: "Playback", keys: "Home", run: () => seek(0) },
  { id: "end", name: "Go to the end", group: "Playback", keys: "End", run: () => seek(ops.lengthOf(here().s)) },
  { id: "loop", name: "Loop", group: "Playback", keys: "Mod+L", run: () => setLoop(!usePlayer.getState().loop) },

  { id: "undo", name: "Undo", group: "Editing", keys: "Mod+Z", run: undo, repeat: true },
  { id: "redo", name: "Redo", group: "Editing", keys: isMac ? "Mod+Shift+Z" : "Mod+Y", run: redo, repeat: true },
  { id: "cut", name: "Cut", group: "Editing", keys: "Mod+X", run: cut },
  { id: "copy", name: "Copy", group: "Editing", keys: "Mod+C", run: copy },
  { id: "paste", name: "Paste at the playhead", group: "Editing", keys: "Mod+V", run: paste },
  { id: "pasteLook", name: "Paste attributes", group: "Editing", keys: "Mod+Shift+V", run: pasteLook },
  { id: "duplicate", name: "Duplicate", group: "Editing", keys: "Mod+D", run: duplicate },
  { id: "delete", name: "Delete", group: "Editing", keys: "Backspace", run: () => remove(false) },
  { id: "rippleDelete", name: "Delete and close the gap", group: "Editing", keys: "Shift+Backspace", run: () => remove(true) },
  { id: "selectAll", name: "Select all", group: "Editing", keys: "Mod+A", run: () => select(here().s.tracks.filter((t) => !t.locked).flatMap((t) => t.clips.map((c) => c.id))) },
  { id: "selectNone", name: "Select nothing", group: "Editing", keys: "Escape", run: () => (select([]), useUi.setState({ keys: [], region: null, tool: "select" })) },
  { id: "group", name: "Group", group: "Editing", keys: "Mod+G", run: () => edit("Group", (p, seq) => ops.group(p, seq, sel(), true)) },
  { id: "ungroup", name: "Ungroup", group: "Editing", keys: "Mod+Shift+G", run: () => edit("Ungroup", (p, seq) => ops.group(p, seq, sel(), false)) },
  { id: "disable", name: "Turn clips off or on", group: "Editing", keys: "Shift+E", run: () => edit("Turn off or on", (p, seq) => { const on = ops.clipsOf(ops.sequence(p, seq), sel()).some((c) => c.disabled); return ops.update(p, seq, sel(), (c) => void (c.disabled = !on)); }) },
  { id: "earlier", name: "Move one frame earlier", group: "Editing", keys: "Alt+Left", run: () => nudge(-1), repeat: true },
  { id: "later", name: "Move one frame later", group: "Editing", keys: "Alt+Right", run: () => nudge(1), repeat: true },

  { id: "split", name: "Split at the playhead", group: "Timeline", keys: "S", run: split },
  { id: "trimStart", name: "Trim the start to the playhead", group: "Timeline", keys: "Q", run: () => trimTo("start") },
  { id: "trimEnd", name: "Trim the end to the playhead", group: "Timeline", keys: "W", run: () => trimTo("end") },
  { id: "marker", name: "Add a marker", group: "Timeline", keys: "M", run: addMarker },
  { id: "markIn", name: "Start of the range", group: "Timeline", keys: "I", run: () => mark("in") },
  { id: "markOut", name: "End of the range", group: "Timeline", keys: "O", run: () => mark("out") },
  { id: "markClear", name: "Clear the range", group: "Timeline", keys: "Alt+X", run: () => mark("clear") },
  { id: "snapping", name: "Snapping", group: "Timeline", keys: "N", run: () => useUi.setState((s) => ({ snapping: !s.snapping })) },
  { id: "toolSelect", name: "Selection tool", group: "Timeline", keys: "V", run: () => useUi.setState({ tool: "select" }) },
  { id: "toolCut", name: "Cutting tool", group: "Timeline", keys: "C", run: () => useUi.setState({ tool: "cut" }) },
  { id: "toolSlip", name: "Slip tool", group: "Timeline", keys: "Y", run: () => useUi.setState({ tool: "slip" }) },
  { id: "toolSlide", name: "Slide tool", group: "Timeline", keys: "U", run: () => useUi.setState({ tool: "slide" }) },
  { id: "zoomIn", name: "Zoom in", group: "Timeline", keys: "Mod+=", run: () => zoomBy(1.4), repeat: true },
  { id: "zoomOut", name: "Zoom out", group: "Timeline", keys: "Mod+-", run: () => zoomBy(1 / 1.4), repeat: true },
  { id: "zoomFit", name: "Show the whole timeline", group: "Timeline", keys: "Shift+Z", run: fitTimeline },
  { id: "clipLeft", name: "Select the previous clip", group: "Timeline", keys: "Mod+Left", run: () => neighbor(-1, 0) },
  { id: "clipRight", name: "Select the next clip", group: "Timeline", keys: "Mod+Right", run: () => neighbor(1, 0) },
  { id: "clipUp", name: "Select on the track above", group: "Timeline", keys: "Mod+Up", run: () => neighbor(0, 1) },
  { id: "clipDown", name: "Select on the track below", group: "Timeline", keys: "Mod+Down", run: () => neighbor(0, -1) },

  { id: "new", name: "New project", group: "Project", keys: "Mod+N", run: () => guard(() => newProject()), anywhere: true },
  { id: "open", name: "Open…", group: "Project", keys: "Mod+O", run: () => guard(() => attempt(() => openProject())), anywhere: true },
  { id: "save", name: "Save", group: "Project", keys: "Mod+S", run: () => attempt(() => saveProject()), anywhere: true },
  { id: "saveAs", name: "Save as…", group: "Project", keys: "Mod+Shift+S", run: () => attempt(() => saveProject(true)), anywhere: true },
  { id: "import", name: "Import media…", group: "Project", keys: "Mod+I", run: () => attempt(pickMedia), anywhere: true },
  { id: "importCaptions", name: "Import subtitles…", group: "Project", keys: "", run: () => attempt(() => importCaptions()) },
  { id: "export", name: "Export…", group: "Project", keys: "Mod+E", run: () => show("export"), anywhere: true },
  { id: "still", name: "Save the current picture…", group: "Project", keys: "Mod+Shift+E", run: () => attempt(saveStill), anywhere: true },
  { id: "archive", name: "Pack the project with its media…", group: "Project", keys: "", run: () => attempt(archiveProject) },
  { id: "projectSettings", name: "Project settings", group: "Project", keys: "Mod+Shift+P", run: () => show("project"), anywhere: true },
  { id: "record", name: "Record…", group: "Project", keys: "Mod+Shift+R", run: () => show("record"), anywhere: true },
  { id: "settings", name: "Settings", group: "Project", keys: "Mod+,", run: () => show("settings"), anywhere: true },

  { id: "panelLeft", name: "Library panel", group: "View", keys: "Mod+1", run: () => setLayout({ showLeft: !useUi.getState().showLeft }), anywhere: true },
  { id: "panelRight", name: "Inspector panel", group: "View", keys: "Mod+2", run: () => setLayout({ showRight: !useUi.getState().showRight }), anywhere: true },
  { id: "panelMixer", name: "Mixer", group: "View", keys: "Mod+3", run: () => setLayout({ showMixer: !useUi.getState().showMixer }), anywhere: true },
  { id: "panelCurves", name: "Keyframe editor", group: "View", keys: "Mod+4", run: () => setLayout({ showCurves: !useUi.getState().showCurves }), anywhere: true },
  { id: "before", name: "Compare without effects", group: "View", keys: "B", run: () => setPlain(!usePlayer.getState().plain) },
  { id: "safeAreas", name: "Safe areas", group: "View", keys: "Shift+A", run: () => useUi.setState((s) => ({ safeAreas: !s.safeAreas })) },
  { id: "shortcuts", name: "Keyboard shortcuts", group: "View", keys: "Mod+/", run: () => show("shortcuts"), anywhere: true },
];
const BY = new Map(COMMANDS.map((c) => [c.id, c]));
export const command = (id: string) => BY.get(id)!;
export const keysOf = (id: string) => useSettings.getState().shortcuts[id] ?? BY.get(id)?.keys ?? "";

/** `Mod+Shift+S`, from a pressed key. Empty while only modifiers are down. */
export function combo(e: Pick<KeyboardEvent, "key" | "code" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">): string {
  if (["Shift", "Control", "Alt", "Meta", "Dead"].includes(e.key) && !/^(Key|Digit)/.test(e.code)) return "";
  const named: Record<string, string> = { " ": "Space", ArrowLeft: "Left", ArrowRight: "Right", ArrowUp: "Up", ArrowDown: "Down", Delete: "Backspace", "+": "=", "?": "/" };
  // Letters come from the key itself, so that other keyboard layouts work, except where Option changes them.
  const letter = e.key.length === 1 && /[a-z0-9]/i.test(e.key) ? e.key.toUpperCase() : e.altKey ? (/^Key([A-Z])$/.exec(e.code)?.[1] ?? /^Digit(\d)$/.exec(e.code)?.[1]) : undefined;
  const key = letter ?? named[e.key] ?? e.key;
  const mod = isMac ? e.metaKey : e.ctrlKey;
  const other = isMac ? e.ctrlKey : e.metaKey;
  const shift = e.shiftKey && (key.length > 1 || /[A-Z0-9]/.test(key) || key === "/");
  return [mod && "Mod", other && "Ctrl", e.altKey && "Alt", shift && !(key === "=" && e.key === "+") && "Shift", key].filter(Boolean).join("+");
}
export function showKeys(keys: string): string {
  if (!keys) return "";
  const names: Record<string, string> = isMac
    ? { Mod: "⌘", Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Left: "←", Right: "→", Up: "↑", Down: "↓", Backspace: "⌫", Escape: "esc" }
    : { Mod: "Ctrl", Ctrl: "Win", Left: "←", Right: "→", Up: "↑", Down: "↓", Backspace: "Del", Escape: "Esc" };
  const parts = keys.endsWith("++") ? [...keys.slice(0, -2).split("+"), "+"] : keys.split("+");
  return parts.map((k) => names[k] ?? k).join(isMac ? "" : "+");
}
export const hint = (id: string) => {
  const k = showKeys(keysOf(id));
  return k ? `${command(id).name} (${k})` : command(id).name;
};

export function listen(): () => void {
  const down = (e: KeyboardEvent) => {
    const el = e.target instanceof HTMLElement ? e.target : null;
    const typing = !!el?.closest("input:not([type=range]):not([type=checkbox]), textarea, [contenteditable=true]");
    const keys = combo(e);
    if (!keys) return;
    const c = COMMANDS.find((x) => keysOf(x.id) === keys);
    if (!c || (e.repeat && !c.repeat)) return;
    const busy = document.querySelector("[role=dialog], [role=menu], [data-radix-popper-content-wrapper] [role=listbox]") !== null;
    if (busy || (typing && !(c.anywhere && c.id !== "new"))) return;
    if (!useProject.getState().project && !["new", "open", "settings", "shortcuts"].includes(c.id)) return;
    // Buttons and sliders keep the keys that operate them.
    if (el && keys === "Space" && el.closest("button, [role=switch], [role=checkbox], [role=tab]") && el.matches(":focus-visible")) return;
    if (el && /^(Left|Right|Up|Down|Home|End)$/.test(keys) && el.closest("input[type=range], [role=slider], [role=separator], [role=tablist], [role=radiogroup], [data-keys]")) return;
    e.preventDefault();
    c.run();
  };
  window.addEventListener("keydown", down);
  return () => window.removeEventListener("keydown", down);
}
