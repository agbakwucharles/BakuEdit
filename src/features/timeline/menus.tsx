import type { MenuItem } from "@/components/ui";
import { reveal } from "@/lib/platform";
import { copy, cut, duplicate, keysOf, paste, pasteLook, remove, showKeys, split } from "@/lib/commands";
import { cutToBeats, normalize, transcribe } from "@/lib/tools";
import { usePlayer } from "@/stores/player";
import { edit, enter, here, useProject } from "@/stores/project";
import { attempt } from "@/stores/toasts";
import { useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Clip, Ticks, Track, TrackKind } from "@/types/project";

const k = (id: string) => showKeys(keysOf(id));
export const TRACKS: { kind: TrackKind; name: string }[] = [
  { kind: "video", name: "Video" }, { kind: "audio", name: "Audio" }, { kind: "overlay", name: "Overlay" }, { kind: "text", name: "Text" }, { kind: "caption", name: "Captions" }, { kind: "adjustment", name: "Adjustment" },
];
export const addTrackItems = (): MenuItem[] => TRACKS.map((t) => ({ label: t.name, onSelect: () => edit(`Add ${t.name.toLowerCase()} track`, (p, seq) => ops.addTrack(p, seq, t.kind)) }));

export function clipMenu(clip: Clip): MenuItem[] {
  const { p, s } = here();
  const f = ops.findClip(s, clip.id);
  if (!f) return [];
  const ids = useProject.getState().selection;
  const m = ops.mediaOf(p, clip);
  const locked = f.track.locked;
  const now = usePlayer.getState().time;
  const inside = now > clip.start && now < ops.end(clip);
  const picked = p.media.find((x) => x.id === useUi.getState().media[0]);
  const grouped = ids.some((id) => ops.findClip(s, id)?.clip.group);
  return [
    { label: "Cut", keys: k("cut"), onSelect: cut, disabled: locked },
    { label: "Copy", keys: k("copy"), onSelect: copy },
    { label: "Duplicate", keys: k("duplicate"), onSelect: duplicate, disabled: locked },
    { label: "Paste attributes", keys: k("pasteLook"), onSelect: pasteLook, disabled: locked || !useUi.getState().clipboard },
    { label: "Split at the playhead", keys: k("split"), onSelect: split, disabled: locked || !inside, separated: true },
    { label: "Hold this picture", onSelect: () => edit("Freeze frame", (x, seq) => ops.freezeAt(x, seq, clip.id, now)), disabled: locked || !inside || !m?.hasVideo || m.kind !== "video" },
    { label: clip.reversed ? "Play forwards" : "Play backwards", onSelect: () => edit("Reverse", (x, seq) => ops.update(x, seq, ids, (c) => void (c.reversed = !clip.reversed))), disabled: locked || (clip.kind !== "sequence" && !(m?.duration ?? 0)) },
    { label: "Detach the sound", onSelect: () => edit("Detach audio", (x, seq) => ops.detachAudio(x, seq, ids)), disabled: locked || !m?.hasVideo || !m.hasAudio || clip.audio.muted },
    { label: "Unlink picture and sound", onSelect: () => edit("Unlink", (x, seq) => ops.update(x, seq, ids, (c) => void delete c.link)), disabled: locked || !clip.link },
    { label: `Replace with “${picked?.name ?? "the media selected in the library"}”`, onSelect: () => picked && edit("Replace clip", (x, seq) => ops.replace(x, seq, clip.id, picked)), disabled: locked || !picked || picked.id === clip.media },
    { label: "Group", keys: k("group"), onSelect: () => edit("Group", (x, seq) => ops.group(x, seq, ids, true)), disabled: ids.length < 2, separated: true },
    { label: "Ungroup", keys: k("ungroup"), onSelect: () => edit("Ungroup", (x, seq) => ops.group(x, seq, ids, false)), disabled: !grouped },
    { label: "Make a compound clip", onSelect: () => edit("Compound clip", (x, seq) => { const r = ops.compound(x, seq, ids, `Compound ${x.sequences.length}`); return { project: r.project, ids: r.id ? [r.id] : [] }; }), disabled: locked },
    ...(clip.kind === "sequence" ? [{ label: "Open the compound clip", onSelect: () => enter(clip.sequence!) }, { label: "Take the compound clip apart", onSelect: () => edit("Take apart", (x, seq) => ops.uncompound(x, seq, clip.id)), disabled: locked }] : []),
    { label: "Captions from speech", onSelect: () => attempt(() => transcribe([clip.id])), disabled: !m?.hasAudio, separated: true },
    { label: "Normalize the loudness", onSelect: () => attempt(() => normalize(ids)), disabled: locked || !m?.hasAudio },
    { label: "Show the file", onSelect: () => attempt(() => reveal(m!.path)), disabled: !m || !!m.placeholder },
    { label: clip.disabled ? "Turn on" : "Turn off", keys: k("disable"), onSelect: () => edit("Turn off or on", (x, seq) => ops.update(x, seq, ids, (c) => void (c.disabled = !clip.disabled))), disabled: locked, separated: true },
    { label: "Delete", keys: k("delete"), onSelect: () => remove(false), disabled: locked, danger: true },
    { label: "Delete and close the gap", keys: k("rippleDelete"), onSelect: () => remove(true), disabled: locked, danger: true },
  ];
}
export function laneMenu(track: Track, at: Ticks): MenuItem[] {
  return [
    { label: "Paste at the playhead", keys: k("paste"), onSelect: paste, disabled: !useUi.getState().clipboard },
    { label: "Close this gap", onSelect: () => edit("Close the gap", (p, seq) => ops.closeGap(p, seq, track.id, at)), disabled: track.locked },
    { label: "Select all clips of the track", onSelect: () => useProject.setState({ selection: track.clips.map((c) => c.id) }) },
    { label: "Cut to the beat", onSelect: () => cutToBeats(track.id), disabled: track.locked || track.kind === "audio" || track.clips.length < 2 },
  ];
}
export function trackMenu(t: Track, index: number, count: number): MenuItem[] {
  const set = (label: string, v: Partial<Track>) => edit(label, (p, seq) => ops.setTrack(p, seq, t.id, v));
  return [
    { label: "Move up", onSelect: () => edit("Move track", (p, seq) => ops.moveTrack(p, seq, t.id, 1)), disabled: index === count - 1 },
    { label: "Move down", onSelect: () => edit("Move track", (p, seq) => ops.moveTrack(p, seq, t.id, -1)), disabled: index === 0 },
    { label: "Height", items: [["Small", 28], ["Medium", 48], ["Large", 72], ["Very large", 120]].map(([label, height]) => ({ label: String(label), onSelect: () => void set("Track height", { height: Number(height) }) })) },
    { label: "Cut to the beat", onSelect: () => cutToBeats(t.id), disabled: t.locked || t.kind === "audio" || t.clips.length < 2, separated: true },
    { label: "Add a track", items: addTrackItems() },
    { label: "Delete the track", onSelect: () => edit("Delete track", (p, seq) => ops.removeTrack(p, seq, t.id)), danger: true, separated: true, disabled: t.locked || count === 1 },
  ];
}
