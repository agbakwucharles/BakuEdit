import { AudioLines, FileQuestion, Film, FolderPlus, Image as ImageIcon, ListFilter, Plus, Upload } from "lucide-react";
import { useMemo, useState } from "react";
import { Badge, Button, IconButton, Menu, type MenuItem } from "@/components/ui";
import { Grid, matches, Nothing, SearchBox, Tile, useSeen } from "@/features/browser/parts";
import { makeProxy, pickMedia, pickMediaFolder, replaceFile } from "@/lib/document";
import { add, replaceWith } from "@/lib/insert";
import { useThumb, useWave } from "@/lib/media";
import { reveal } from "@/lib/platform";
import { clock, seconds, showFps } from "@/lib/time";
import { bytes, cn, folderOf } from "@/lib/utils";
import { findBeats } from "@/lib/tools";
import { askText, askYes } from "@/stores/ask";
import { audition, hush, useLibrary } from "@/stores/library";
import { edit, setMedia, useProject, usesOf } from "@/stores/project";
import { attempt } from "@/stores/toasts";
import { show, useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Media, Project } from "@/types/project";

const FILTERS = [{ id: "all", name: "Everything" }, { id: "video", name: "Video" }, { id: "audio", name: "Audio" }, { id: "image", name: "Pictures" }, { id: "unused", name: "Not used yet" }, { id: "missing", name: "Missing" }] as const;
const SORTS = [{ id: "added", name: "Order of import" }, { id: "name", name: "Name" }, { id: "duration", name: "Length" }, { id: "size", name: "Size" }, { id: "kind", name: "Kind" }] as const;
type Filter = (typeof FILTERS)[number]["id"];
type Sort = (typeof SORTS)[number]["id"];

/** A small waveform as one path */
export function WavePicture({ media, className }: { media: Media; className?: string }) {
  const { value } = useWave(media);
  const d = useMemo(() => (value ? outline(value, 80) : ""), [value]);
  return (
    <svg viewBox="0 0 80 40" preserveAspectRatio="none" className={cn("absolute inset-0 size-full", className)} aria-hidden>
      <path d={d} fill="var(--clip-audio, #3f9d6b)" />
    </svg>
  );
}
function outline(w: Int8Array, n: number): string {
  const pairs = w.length / 2;
  let [up, down] = ["", ""];
  for (let i = 0; i < n; i++) {
    let [lo, hi] = [0, 0];
    for (let j = Math.floor((i * pairs) / n); j < Math.max(Math.floor((i * pairs) / n) + 1, Math.floor(((i + 1) * pairs) / n)); j++) {
      lo = Math.min(lo, w[j * 2] ?? 0);
      hi = Math.max(hi, w[j * 2 + 1] ?? 0);
    }
    up += `L${i} ${20 - (hi / 127) * 18 - 0.3}`;
    down = `L${i} ${20 - (lo / 127) * 18 + 0.3}${down}`;
  }
  return `M0 20${up}${down}Z`;
}
export function MediaPicture({ media }: { media: Media }) {
  const [ref, seen] = useSeen<HTMLDivElement>();
  const { value, failed } = useThumb(seen ? media : undefined);
  const Icon = media.kind === "video" ? Film : media.kind === "audio" ? AudioLines : ImageIcon;
  return (
    <div ref={ref} className="absolute inset-0 flex items-center justify-center">
      {value ? <img src={value} alt="" draggable={false} className={cn("size-full object-contain", media.hasAlpha && "checker")} /> : media.kind === "audio" && !media.placeholder && seen ? <WavePicture media={media} /> : media.placeholder ? <FileQuestion className="size-6 text-warn" aria-hidden /> : <Icon className={cn("size-6 text-faint", failed && "text-bad")} aria-hidden />}
      {media.duration > 0 && <span className="absolute right-1 bottom-1 rounded bg-black/70 px-1 text-[10px] text-white tabular-nums">{clock(seconds(media.duration))}</span>}
    </div>
  );
}
const listen = (m: Media) => (useLibrary.getState().playing?.id === m.id ? hush() : void audition(m.id, m.path));

async function removeMedia(p: Project, ids: string[]): Promise<void> {
  const used = ids.filter((id) => usesOf(p, id)).length;
  if (used && !(await askYes("Remove media that is in use?", "Its clips are removed from the timeline too. The files on the computer stay.", "Remove", true))) return;
  const gone = new Set(ids);
  edit("Remove media", (x) => ({ ...x, media: x.media.filter((m) => !gone.has(m.id)), sequences: x.sequences.map((s) => ({ ...s, tracks: s.tracks.map((t) => ({ ...t, clips: t.clips.filter((c) => !c.media || !gone.has(c.media)) })) })) }));
  useUi.setState({ media: [] });
}
function menu(m: Media, ids: string[]): MenuItem[] {
  const { project, selection, missing } = useProject.getState();
  if (!project) return [];
  const s = ops.sequence(project, useProject.getState().seq);
  const clips = s.tracks.flatMap((t) => t.clips).filter((c) => c.media === m.id).map((c) => c.id);
  return [
    { label: "Add at the playhead", onSelect: () => add({ kind: "media", ids }) },
    { label: "Replace the selected clip with this", onSelect: () => replaceWith(m), disabled: selection.length !== 1 },
    { label: "Select its clips", onSelect: () => useProject.setState({ selection: clips }), disabled: !clips.length },
    ...(m.hasAudio ? [{ label: "Listen", onSelect: () => listen(m), disabled: !!m.placeholder, separated: true }, { label: "Find the beats", onSelect: () => attempt(() => findBeats(m)), disabled: !!m.placeholder }] : []),
    ...(m.kind === "video" ? [m.proxy ? { label: "Stop using the proxy", onSelect: () => setMedia(m.id, { proxy: undefined }) } : { label: "Make a proxy for smooth editing", onSelect: () => attempt(() => makeProxy(m)), disabled: !!m.placeholder }] : []),
    { label: "Rename…", onSelect: () => void askText("Rename", m.name).then((name) => name && edit("Rename media", (p) => ({ ...p, media: p.media.map((x) => (x.id === m.id ? { ...x, name } : x)) }))), separated: true },
    { label: missing.includes(m.id) || m.placeholder ? "Choose the file…" : "Link to another file…", onSelect: () => attempt(() => replaceFile(m.id)) },
    { label: "Show the file", onSelect: () => attempt(() => reveal(m.path)), disabled: !!m.placeholder },
    { label: "Remove from the project", danger: true, separated: true, onSelect: () => void removeMedia(project, ids) },
  ];
}

export function MediaPanel() {
  const project = useProject((s) => s.project);
  const missing = useProject((s) => s.missing);
  const picked = useUi((s) => s.media);
  const [q, setQ] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [sort, setSort] = useState<Sort>("added");
  if (!project) return null;
  const list = project.media.filter((m) => {
    if (!matches(q, m.name, m.kind, m.videoCodec, m.audioCodec)) return false;
    if (filter === "unused") return !usesOf(project, m.id);
    if (filter === "missing") return missing.includes(m.id) || !!m.placeholder;
    return filter === "all" || m.kind === filter || (filter === "image" && m.kind === "svg");
  });
  if (sort !== "added") list.sort((a, b) => (sort === "name" ? a.name.localeCompare(b.name, undefined, { numeric: true }) : sort === "kind" ? a.kind.localeCompare(b.kind) : b[sort] - a[sort]));
  const one = picked.length === 1 ? project.media.find((m) => m.id === picked[0]) : undefined;
  const choose = (e: React.MouseEvent, id: string) => {
    const i = list.findIndex((m) => m.id === id);
    const from = list.findIndex((m) => m.id === picked[picked.length - 1]);
    useUi.setState({ media: e.shiftKey && from >= 0 ? list.slice(Math.min(i, from), Math.max(i, from) + 1).map((m) => m.id) : e.metaKey || e.ctrlKey ? (picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id]) : [id] });
  };
  return (
    <>
      <div className="flex shrink-0 gap-1.5 border-b p-2">
        <Button variant="primary" className="flex-1" onClick={() => attempt(pickMedia)}><Upload />Import</Button>
        <IconButton label="Import a folder" onClick={() => attempt(pickMediaFolder)}><FolderPlus /></IconButton>
      </div>
      <SearchBox label="Search media" value={q} onChange={setQ}>
        <Menu trigger={<Button variant="ghost" size="icon" aria-label="Filter and sort" aria-pressed={filter !== "all"}><ListFilter /></Button>} items={[...FILTERS.map((f) => ({ label: f.name, checked: filter === f.id, onSelect: () => setFilter(f.id) })), ...SORTS.map((s, i) => ({ label: `Sort: ${s.name.toLowerCase()}`, checked: sort === s.id, separated: i === 0, onSelect: () => setSort(s.id) }))]} />
      </SearchBox>
      {missing.length > 0 && (
        <button type="button" onClick={() => show("relink")} className="border-b bg-warn/10 px-3 py-1.5 text-left text-xs text-warn">
          {missing.length === 1 ? "1 file is missing." : `${missing.length} files are missing.`} Find them…
        </button>
      )}
      <div className="min-h-0 flex-1 overflow-y-auto" onClick={(e) => e.target === e.currentTarget && useUi.setState({ media: [] })}>
        <Grid>
          {list.map((m) => {
            const ids = picked.includes(m.id) ? picked : [m.id];
            const gone = missing.includes(m.id) || !!m.placeholder;
            const uses = usesOf(project, m.id);
            return (
              <Tile
                key={m.id}
                what={{ kind: "media", ids }}
                name={m.name}
                wide
                picture={<MediaPicture media={m} />}
                note={gone ? <Badge tone="warn">Missing</Badge> : <>{m.proxy && <Badge>Proxy</Badge>}{uses > 0 && <span className="text-[10px] text-faint tabular-nums" title={`Used ${uses} times`}>{uses}×</span>}</>}
                add={() => add({ kind: "media", ids })}
                addLabel="Add at the playhead"
                selected={picked.includes(m.id)}
                onSelect={(e) => choose(e, m.id)}
                menu={() => menu(m, ids)}
              />
            );
          })}
        </Grid>
        {!project.media.length ? (
          <Nothing>
            <p>Import videos, pictures and sound, or drop files into the window. Your files stay where they are, and nothing is uploaded.</p>
            <Button onClick={() => attempt(pickMedia)}><Plus />Choose files</Button>
          </Nothing>
        ) : (
          !list.length && <Nothing>Nothing matches.</Nothing>
        )}
      </div>
      {one && <Details m={one} p={project} />}
    </>
  );
}
function Details({ m, p }: { m: Media; p: Project }) {
  const rows: [string, string][] = [];
  if (m.width) rows.push(["Picture", `${m.width} × ${m.height}${m.kind === "video" ? `, ${showFps(m.fps)} fps` : ""}`]);
  if (m.videoCodec) rows.push(["Codec", [m.videoCodec, m.audioCodec, m.color].filter(Boolean).join(", ")]);
  if (m.hasAudio) rows.push(["Sound", `${m.sampleRate / 1000} kHz, ${m.channels === 1 ? "mono" : m.channels === 2 ? "stereo" : `${m.channels} channels`}`]);
  if (m.size) rows.push(["Size", bytes(m.size)]);
  if (m.beats) rows.push(["Beats", String(m.beats.length)]);
  if (m.asset) rows.push(["License", `${m.asset.license}, ${m.asset.author}`]);
  rows.push(["Used", `${usesOf(p, m.id)} times`]);
  if (m.path) rows.push(["Folder", folderOf(m.path)]);
  return (
    <dl className="grid max-h-44 shrink-0 grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 overflow-y-auto border-t p-2.5 text-xs">
      <dt className="col-span-2 mb-1 truncate font-medium" title={m.name}>{m.name}</dt>
      {m.placeholder && <dd className="col-span-2 text-warn">{m.placeholder}</dd>}
      {rows.map(([k, v]) => (
        <div key={k} className="contents">
          <dt className="text-faint">{k}</dt>
          <dd className="truncate" title={v}>{v}</dd>
        </div>
      ))}
    </dl>
  );
}
