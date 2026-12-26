import { Download, FolderInput, ListFilter, Pause, Play, Plus, RefreshCw, X } from "lucide-react";
import { useMemo, useState } from "react";
import { Button, Dialog, IconButton, Menu, type MenuItem, Select } from "@/components/ui";
import { WavePicture } from "@/features/browser/MediaPanel";
import { Chips, Heart, matches, Nothing, SearchBox } from "@/features/browser/parts";
import { pickMedia } from "@/lib/document";
import { startDrag } from "@/lib/drag";
import { add, replaceWithAsset } from "@/lib/insert";
import { browse } from "@/lib/platform";
import { clock, seconds } from "@/lib/time";
import { findBeats } from "@/lib/tools";
import { bytes } from "@/lib/utils";
import { type Asset, audition, downloadAsset, fetchCatalog, hush, takeAsset, useLibrary } from "@/stores/library";
import { cancelJob, useJobs } from "@/stores/jobs";
import { useProject } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { attempt } from "@/stores/toasts";
import { openSettings, useUi } from "@/stores/ui";
import type { Media } from "@/types/project";

const SECTIONS = [
  { id: "music", name: "Music" }, { id: "sfx", name: "Sound effects" }, { id: "ambience", name: "Ambience" }, { id: "transition", name: "Transitions" },
  { id: "downloaded", name: "Downloaded" }, { id: "favorites", name: "Favorites" }, { id: "recent", name: "Recently used" }, { id: "own", name: "Your files" },
] as const;
type Section = (typeof SECTIONS)[number]["id"];
const LENGTHS = [{ value: "", label: "Any length" }, { value: "0-3", label: "Up to 3 s" }, { value: "3-15", label: "3 to 15 s" }, { value: "15-60", label: "15 to 60 s" }, { value: "60-120", label: "1 to 2 min" }, { value: "120-99999", label: "Over 2 min" }];
const SPEEDS = [{ value: "", label: "Any tempo" }, { value: "0-80", label: "Slow, to 80 BPM" }, { value: "80-110", label: "Medium, 80 to 110" }, { value: "110-130", label: "Fast, 110 to 130" }, { value: "130-999", label: "Very fast, over 130" }];
const SORTS = [{ value: "name", label: "Name" }, { value: "duration", label: "Length" }, { value: "bpm", label: "Tempo" }, { value: "category", label: "Genre" }];
const NONE = { category: "", mood: "", instrument: "", length: "", speed: "" };
const within = (v: number | null, r: string) => {
  if (!r) return true;
  const [a, b] = r.split("-").map(Number);
  return v !== null && v >= a! && v < b!;
};
const distinct = (l: string[]) => [...new Set(l)].sort((a, b) => a.localeCompare(b));
const choices = (all: string, l: string[]) => [{ value: "", label: all }, ...distinct(l).map((x) => ({ value: x, label: x }))];

export function AudioPanel() {
  const { assets, ready, recent } = useLibrary();
  const favorites = useUi((s) => s.favorites);
  const project = useProject((s) => s.project);
  const url = useSettings((s) => s.catalogUrl);
  const [section, setSection] = useState<Section>("music");
  const [q, setQ] = useState("");
  const [f, setF] = useState(NONE);
  const [sort, setSort] = useState("name");
  const [filters, setFilters] = useState(false);
  const [about, setAbout] = useState<Asset | null>(null);
  const sounds = useMemo(() => assets.filter((a) => a.kind !== "lut" && a.kind !== "preset"), [assets]);
  const pool = sounds.filter((a) => (section === "downloaded" ? a.path : section === "favorites" ? favorites.has(`asset:${a.id}`) : section === "recent" ? recent.includes(a.id) : a.kind === section));
  const list = pool.filter((a) => matches(q, a.name, a.category, ...a.moods, ...a.tags, ...a.instruments) && (!f.category || a.category === f.category) && (!f.mood || a.moods.includes(f.mood)) && (!f.instrument || a.instruments.includes(f.instrument)) && within(a.duration, f.length) && within(a.bpm, f.speed));
  if (section === "recent") list.sort((a, b) => recent.indexOf(a.id) - recent.indexOf(b.id));
  else list.sort((a, b) => (sort === "name" ? a.name.localeCompare(b.name) : sort === "category" ? a.category.localeCompare(b.category) || a.name.localeCompare(b.name) : sort === "bpm" ? (a.bpm ?? 999) - (b.bpm ?? 999) : a.duration - b.duration));
  const own = (project?.media ?? []).filter((m) => m.hasAudio && !m.hasVideo && !m.asset && matches(q, m.name));
  const narrowed = Object.values(f).filter(Boolean).length;
  return (
    <>
      <SearchBox label={section === "own" ? "Search your sounds" : "Search by name, genre, mood…"} value={q} onChange={setQ}>
        {section !== "own" && <IconButton label={filters ? "Hide the filters" : "Show the filters"} aria-pressed={filters || narrowed > 0} onClick={() => setFilters(!filters)}><ListFilter /></IconButton>}
        <IconButton label={url ? "Refresh the list of the online library" : "No online library is set"} disabled={!url} onClick={() => void fetchCatalog()}><RefreshCw /></IconButton>
      </SearchBox>
      <Chips label="Section" items={SECTIONS} value={section} onChange={(s) => (setSection(s), setF(NONE))} />
      {filters && section !== "own" && (
        <div className="grid shrink-0 grid-cols-2 gap-1.5 border-b p-2">
          <Select label="Genre" value={f.category} onChange={(category) => setF({ ...f, category })} options={choices("Any genre", pool.map((a) => a.category))} />
          <Select label="Mood" value={f.mood} onChange={(mood) => setF({ ...f, mood })} options={choices("Any mood", pool.flatMap((a) => a.moods))} />
          <Select label="Instrument" value={f.instrument} onChange={(instrument) => setF({ ...f, instrument })} options={choices("Any instrument", pool.flatMap((a) => a.instruments))} />
          <Select label="Length" value={f.length} onChange={(length) => setF({ ...f, length })} options={LENGTHS} />
          <Select label="Tempo" value={f.speed} onChange={(speed) => setF({ ...f, speed })} options={SPEEDS} />
          <Select label="Sort by" value={sort} onChange={setSort} options={SORTS.map((s) => ({ ...s, label: `Sort: ${s.label.toLowerCase()}` }))} />
          {narrowed > 0 && <Button size="sm" className="col-span-2" onClick={() => setF(NONE)}>Clear the filters</Button>}
        </div>
      )}
      <ul className="rows min-h-0 flex-1 overflow-y-auto">
        {section === "own" ? own.map((m) => <Own key={m.id} m={m} />) : list.map((a) => <Row key={a.id} a={a} about={() => setAbout(a)} />)}
        {section === "own" && !own.length && (
          <Nothing>
            <p>Sound files that you import appear here.</p>
            <Button onClick={() => attempt(pickMedia)}><FolderInput />Import sound</Button>
          </Nothing>
        )}
        {section !== "own" && ready && !list.length && (
          <Nothing>
            <p>{section === "favorites" && !pool.length ? "Mark sounds with the star to find them here." : section === "recent" && !pool.length ? "Sounds that you use appear here." : "Nothing matches."}</p>
            {!pool.length && section !== "favorites" && section !== "recent" && <Button onClick={() => useUi.setState({ section: "packs" })}>Open the asset packs</Button>}
          </Nothing>
        )}
      </ul>
      <p className="shrink-0 border-t px-2.5 py-1.5 text-xs text-faint">
        {section === "own" ? `${own.length} sounds` : `${list.length} of ${pool.length} sounds, ${sounds.filter((a) => a.path).length} on this computer`}
        {!url && <> · <button type="button" className="underline" onClick={() => openSettings("library")}>Online library</button></>}
      </p>
      <About a={about} onClose={() => setAbout(null)} />
    </>
  );
}

/** A waveform that shows and changes the position while listening */
function Listen({ id, name, path, children }: { id: string; name: string; path: string | null; children: React.ReactNode }) {
  const playing = useLibrary((s) => (s.playing?.id === id ? s.playing : null));
  const part = playing && playing.duration ? playing.time / playing.duration : 0;
  return (
    <button
      type="button"
      aria-label={playing ? `Stop ${name}` : `Listen to ${name}`}
      className="relative h-8 w-full overflow-hidden rounded bg-raised/50"
      onPointerDown={(e) => e.stopPropagation()}
      onClick={(e) => {
        const r = e.currentTarget.getBoundingClientRect();
        // With the keyboard there is no position, and the same key stops it.
        if (e.detail === 0 && playing) hush();
        else void audition(id, playing?.path ?? path, playing?.duration && e.detail ? ((e.clientX - r.left) / r.width) * playing.duration : 0);
      }}
    >
      {children}
      {playing && <span className="absolute inset-y-0 left-0 border-r border-accent bg-accent/15" style={{ width: `${part * 100}%` }} />}
    </button>
  );
}
/** The catalog stores the height of each bar from 0 to 99. */
const Bars = ({ v }: { v: number[] }) => (
  <svg viewBox={`0 0 ${Math.max(1, v.length)} 2`} preserveAspectRatio="none" className="absolute inset-0 size-full" aria-hidden>
    <path d={v.map((x, i) => `M${i + 0.1} ${1 - Math.max(0.03, x / 99)}h.8v${2 * Math.max(0.03, x / 99)}h-.8z`).join("")} fill="var(--wave)" />
  </svg>
);
function PlayButton({ id, name, path }: { id: string; name: string; path: string | null }) {
  const on = useLibrary((s) => s.playing?.id === id);
  return <IconButton label={on ? `Stop ${name}` : `Listen to ${name}`} onPointerDown={(e) => e.stopPropagation()} onClick={() => (on ? hush() : void audition(id, path))}>{on ? <Pause /> : <Play />}</IconButton>;
}

function Row({ a, about }: { a: Asset; about: () => void }) {
  const loading = useLibrary((s) => s.loading[`asset:${a.id}`]);
  const progress = useJobs((s) => (loading === undefined ? null : (s.list.find((j) => j.id === loading)?.progress ?? 0)));
  const one = useProject((s) => s.selection.length === 1);
  const items: MenuItem[] = [
    { label: "Add at the playhead", onSelect: () => add({ kind: "asset", id: a.id }) },
    { label: "Replace the selected clip", onSelect: () => attempt(() => replaceWithAsset(a)), disabled: !one },
    { label: "Add with beat markers", onSelect: () => attempt(() => addWithBeats(a)), disabled: a.kind !== "music" },
    { label: a.path ? "On this computer" : `Download (${bytes(a.size)})`, onSelect: () => void downloadAsset(a), disabled: !!a.path || !a.remote },
    { label: "License and details…", onSelect: about, separated: true },
  ];
  return (
    <li className="group border-b px-2 py-1.5 hover:bg-raised/40" data-asset={a.id} onPointerDown={(e) => (a.path || a.remote) && startDrag(e, { kind: "asset", id: a.id }, a.name)} onDoubleClick={() => (hush(), add({ kind: "asset", id: a.id }))}>
      <div className="flex items-center gap-1.5">
        <PlayButton id={a.id} name={a.name} path={a.path} />
        <div className="min-w-0 flex-1">
          <div className="truncate" title={a.name}>{a.name}</div>
          <div className="truncate text-xs text-faint">{[clock(a.duration, a.duration < 10 ? 1 : 0), a.bpm && `${Math.round(a.bpm)} BPM`, a.category, a.moods[0]].filter(Boolean).join(" · ")}</div>
        </div>
        {loading !== undefined ? (
          <>
            <span className="text-xs text-muted tabular-nums">{Math.round((progress ?? 0) * 100)} %</span>
            <IconButton label="Pause the download" size="tiny" onClick={() => attempt(() => cancelJob(loading))}><X /></IconButton>
          </>
        ) : (
          !a.path && a.remote && <IconButton label={`Download ${bytes(a.size)}`} size="tiny" onClick={() => void downloadAsset(a)}><Download /></IconButton>
        )}
        <Heart kind="asset" id={a.id} name={a.name} />
        <Menu trigger={<Button variant="ghost" size="tiny" aria-label={`More for ${a.name}`} onPointerDown={(e) => e.stopPropagation()}>⋯</Button>} items={items} />
        <IconButton label="Add at the playhead" size="tiny" onPointerDown={(e) => e.stopPropagation()} onClick={() => add({ kind: "asset", id: a.id })}><Plus /></IconButton>
      </div>
      {a.kind !== "sfx" && a.kind !== "transition" && a.preview.length > 0 && <div className="mt-1"><Listen id={a.id} name={a.name} path={a.path}><Bars v={a.preview} /></Listen></div>}
    </li>
  );
}
async function addWithBeats(a: Asset): Promise<void> {
  const m = await takeAsset(a.id);
  if (!m) return;
  if (!m.beats) await findBeats(m);
  add({ kind: "asset", id: a.id });
}
function Own({ m }: { m: Media }) {
  return (
    <li className="border-b px-2 py-1.5 hover:bg-raised/40" onPointerDown={(e) => startDrag(e, { kind: "media", ids: [m.id] }, m.name)} onDoubleClick={() => add({ kind: "media", ids: [m.id] })}>
      <div className="flex items-center gap-1.5">
        <PlayButton id={m.id} name={m.name} path={m.path} />
        <div className="min-w-0 flex-1">
          <div className="truncate" title={m.name}>{m.name}</div>
          <div className="text-xs text-faint">{clock(seconds(m.duration))}</div>
        </div>
        <IconButton label="Add at the playhead" size="tiny" onClick={() => add({ kind: "media", ids: [m.id] })}><Plus /></IconButton>
      </div>
      <div className="mt-1"><Listen id={m.id} name={m.name} path={m.path}><WavePicture media={m} /></Listen></div>
    </li>
  );
}
function About({ a, onClose }: { a: Asset | null; onClose: () => void }) {
  const packs = useLibrary((s) => s.packs);
  if (!a) return null;
  const rows: [string, React.ReactNode][] = [
    ["Author", a.author], ["Source", a.source], ["License", <button key="l" type="button" className="underline" onClick={() => attempt(() => browse(a.license.url))}>{a.license.id}</button>],
    ["Commercial use", a.license.commercial ? "Allowed" : "Not allowed"], ["Passing on the file", a.license.redistribution ? "Allowed" : "Not allowed"], ["Credit", a.license.attribution || "Not required"],
    ["Length", clock(a.duration, 1)], ["Tempo", a.bpm ? `${Math.round(a.bpm)} BPM` : "–"], ["Key", a.key ?? "–"], ["Moods", a.moods.join(", ") || "–"], ["Instruments", a.instruments.join(", ") || "–"], ["Tags", a.tags.join(", ") || "–"],
    ["File", `${a.format.toUpperCase()}, ${bytes(a.size)}`], ["Pack", packs.find((p) => p.id === a.pack)?.name ?? a.pack], ["SHA-256", <code key="c" className="text-[10px] break-all">{a.sha256}</code>],
  ];
  return (
    <Dialog open onClose={onClose} title={a.name} description={a.category} footer={<Button variant="primary" onClick={() => (add({ kind: "asset", id: a.id }), onClose())}><Plus />Add to the timeline</Button>}>
      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
        {rows.map(([k, v]) => <div key={k} className="contents"><dt className="text-muted">{k}</dt><dd className="min-w-0">{v}</dd></div>)}
      </dl>
      <p className="mt-3 text-xs text-faint">The license lets you use this sound. It cannot rule out that an automatic service somewhere reports it by mistake. The credits report of the project lists everything that you used.</p>
    </Dialog>
  );
}
