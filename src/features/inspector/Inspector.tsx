import { MousePointerClick } from "lucide-react";
import { useMemo } from "react";
import { Button, Checkbox, Input } from "@/components/ui";
import { AnimateTab } from "@/features/inspector/Animate";
import { ColorTab } from "@/features/inspector/ColorTab";
import { FocusContext, Group, Line, useFocus } from "@/features/inspector/controls";
import { EffectsTab } from "@/features/inspector/EffectsTab";
import { PictureTab } from "@/features/inspector/Picture";
import { SoundTab } from "@/features/inspector/SoundTab";
import { SpeedTab } from "@/features/inspector/SpeedTab";
import { TextTab } from "@/features/inspector/TextTab";
import { reveal } from "@/lib/platform";
import { clock, parseTimecode, seconds, showFps, timecode } from "@/lib/time";
import { cn, plural } from "@/lib/utils";
import { change, edit, enter, focused, useProject } from "@/stores/project";
import { attempt, toast } from "@/stores/toasts";
import { show, type Tab, useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Clip, Media, Project, Track } from "@/types/project";

const TABS: { id: Tab; name: string; panel: React.ReactNode; when: (c: Clip, m: Media | undefined, sound: boolean) => boolean }[] = [
  { id: "text", name: "Text", panel: <TextTab />, when: (c) => !!c.text },
  { id: "picture", name: "Picture", panel: <PictureTab />, when: (_c, _m, sound) => !sound },
  { id: "animate", name: "Animate", panel: <AnimateTab />, when: (_c, _m, sound) => !sound },
  { id: "effects", name: "Effects", panel: <EffectsTab />, when: (_c, _m, sound) => !sound },
  { id: "color", name: "Color", panel: <ColorTab />, when: (_c, _m, sound) => !sound },
  { id: "speed", name: "Speed", panel: <SpeedTab />, when: (c, m) => c.kind === "sequence" || (!!m && m.kind !== "image" && m.kind !== "svg") },
  { id: "audio", name: "Audio", panel: <SoundTab />, when: (c, m) => c.kind === "sequence" || !!m?.hasAudio },
  { id: "clip", name: "Clip", panel: <ClipTab />, when: () => true },
];
/** Only the tabs that make sense for a clip */
function tabsFor(p: Project, c: Clip, t: Track): { id: Tab; name: string; panel: React.ReactNode }[] {
  const m = ops.mediaOf(p, c);
  const sound = ops.isSound(p, c, t);
  const list = TABS.filter((x) => x.when(c, m, sound));
  return c.shape || c.kind === "solid" ? [{ id: "text", name: "Shape", panel: <TextTab /> }, ...list] : list;
}
export function Inspector() {
  const { project, seq, selection } = useProject((s) => s);
  const tab = useUi((s) => s.tab);
  const f = useMemo(() => focused(project, seq, selection), [project, seq, selection]);
  const focus = useMemo(() => (f && project ? { ...f, project, many: selection.length } : null), [f, project, selection.length]);
  if (!project) return null;
  if (!focus) return <Empty p={project} seq={seq} />;
  const tabs = tabsFor(project, focus.clip, focus.track);
  const now = tabs.find((t) => t.id === tab) ?? tabs.find((t) => t.id === "audio" && ops.isSound(project, focus.clip, focus.track)) ?? tabs[0]!;
  const keys = (e: React.KeyboardEvent) => {
    const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    e.stopPropagation();
    const next = tabs[(tabs.indexOf(now) + d + tabs.length) % tabs.length]!;
    useUi.setState({ tab: next.id });
    document.getElementById(`tab-${next.id}`)?.focus();
  };
  return (
    <FocusContext.Provider value={focus}>
      <aside aria-label="Inspector" className="flex h-full min-w-0 flex-col bg-surface">
        <div className="flex h-8 shrink-0 items-center gap-2 border-b px-3">
          <span className="min-w-0 flex-1 truncate font-medium" title={focus.clip.name}>{selection.length > 1 && !focus.clip.link ? plural(selection.length, "clip") : focus.clip.name || focus.clip.kind}</span>
          {focus.track.locked && <span className="text-xs text-warn">Locked</span>}
        </div>
        <div role="tablist" aria-label="Properties" onKeyDown={keys} className="flex shrink-0 border-b px-1 py-1">
          {tabs.map((t) => <button key={t.id} id={`tab-${t.id}`} type="button" role="tab" aria-selected={t.id === now.id} tabIndex={t.id === now.id ? 0 : -1} onClick={() => useUi.setState({ tab: t.id })} className={cn("h-6 min-w-0 flex-auto rounded px-1 text-xs text-muted hover:text-foreground", t.id === now.id && "bg-raised font-medium text-foreground")}>{t.name}</button>)}
        </div>
        <fieldset disabled={focus.track.locked} role="tabpanel" aria-labelledby={`tab-${now.id}`} className={cn("min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto", focus.track.locked && "pointer-events-none opacity-50")} key={`${focus.clip.id}${now.id}`}>
          {now.panel}
        </fieldset>
      </aside>
    </FocusContext.Provider>
  );
}
function Empty({ p, seq }: { p: Project; seq: string }) {
  const s = ops.sequence(p, seq);
  const rows: [string, string][] = [["Size", `${p.settings.width} × ${p.settings.height}`], ["Frame rate", `${showFps(p.settings.fps)} fps`], ["Length", clock(seconds(ops.lengthOf(s)), 1)], ["Tracks", String(s.tracks.length)], ["Clips", String(s.tracks.reduce((n, t) => n + t.clips.length, 0))]];
  return (
    <aside aria-label="Inspector" className="flex h-full flex-col gap-4 bg-surface p-4">
      <div className="flex flex-col items-center gap-2 py-4 text-center text-muted"><MousePointerClick className="size-5 text-faint" aria-hidden /><p>Select a clip to change how it looks and sounds.</p></div>
      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1"><dt className="col-span-2 mb-1 font-medium">{p.name}</dt>{rows.map(([k, v]) => <div key={k} className="contents"><dt className="text-muted">{k}</dt><dd className="tabular-nums">{v}</dd></div>)}</dl>
      <Button onClick={() => show("project")}>Project settings</Button>
    </aside>
  );
}
function ClipTab() {
  const { clip, media, project, track, many } = useFocus();
  const { fps } = project.settings;
  const seq = useProject((s) => s.seq);
  const at = (label: string, value: number, put: (t: number) => void) => (
    <Line label={label}><Input key={value} aria-label={label} className="h-6 tabular-nums" defaultValue={timecode(fps, value)} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} onBlur={(e) => {
      if (e.target.value === timecode(fps, value)) return;
      const t = parseTimecode(fps, e.target.value);
      if (t === undefined) toast("Enter a time like 00:01:05:12, 1:05 or 12.5s.", "warn");
      else put(t);
      e.target.value = timecode(fps, value);
    }} /></Line>
  );
  return (
    <>
      <Group title="Clip">
        <Line label="Name"><Input className="h-6" aria-label="Name" value={clip.name} onChange={(e) => edit("Rename", (p, q) => ops.update(p, q, [clip.id], (c) => void (c.name = e.target.value)), { merge: "name" })} /></Line>
        {at("Start", clip.start, (t) => edit("Move", (p, q) => ops.move(p, q, ops.partners(ops.sequence(p, q), [clip.id]), t - clip.start)))}
        {at("Length", clip.duration, (t) => edit("Trim", (p, q) => ops.trim(p, q, clip.id, "end", t - clip.duration)))}
        {media && media.duration > 0 && !clip.freeze && at("Source from", clip.sourceIn, (t) => edit("Slip", (p, q) => ops.slip(p, q, clip.id, t - clip.sourceIn)))}
        <Line label="Track"><span className="truncate">{track.name}</span></Line>
        <Checkbox checked={!clip.disabled} onCheckedChange={(v) => change("Turn off or on", (c) => void (c.disabled = v !== true))}>Visible and audible</Checkbox>
        {many > 1 && <p className="text-xs text-faint">Name and times apply to “{clip.name}” only.</p>}
      </Group>
      {clip.kind === "sequence" && <Group title="Compound clip"><Button size="sm" onClick={() => enter(clip.sequence!)}>Open</Button><Button size="sm" onClick={() => edit("Take apart", (p, q) => ops.uncompound(p, q, clip.id))}>Take it apart</Button></Group>}
      {media && (
        <Group title="Source">
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-xs">
            <dt className="text-muted">File</dt><dd className="truncate" title={media.path}>{media.name}</dd>
            {media.width > 0 && <><dt className="text-muted">Picture</dt><dd>{media.width} × {media.height}{media.kind === "video" ? `, ${showFps(media.fps)} fps` : ""}</dd></>}
            {(media.videoCodec || media.audioCodec) && <><dt className="text-muted">Codec</dt><dd>{[media.videoCodec, media.audioCodec].filter(Boolean).join(", ")}</dd></>}
            {media.asset && <><dt className="text-muted">License</dt><dd>{media.asset.license}, {media.asset.author}</dd></>}
          </dl>
          {!media.placeholder && <Button size="sm" onClick={() => attempt(() => reveal(media.path))}>Show the file</Button>}
          {media.placeholder && <p className="text-xs text-warn">This is a place for “{media.placeholder}”. Drop a file from the library onto the clip to fill it.</p>}
        </Group>
      )}
      {(clip.group || clip.link) && <Group title="Connections">
        {clip.group && <Button size="sm" onClick={() => edit("Ungroup", (p, q) => ops.group(p, q, [clip.id], false))}>Ungroup</Button>}
        {clip.link && <Button size="sm" onClick={() => edit("Unlink", (p, q) => ops.update(p, q, ops.partners(ops.sequence(p, seq), [clip.id]), (c) => void delete c.link))}>Unlink picture and sound</Button>}
      </Group>}
    </>
  );
}
