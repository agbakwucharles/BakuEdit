import { Download, ExternalLink, FolderInput, FolderOpen, RotateCcw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Badge, Button, Dialog, IconButton, Input, Select, Switch } from "@/components/ui";
import type { Model } from "@/features/captions/Captions";
import { LANGUAGES } from "@/features/captions/Captions";
import { FORMATS } from "@/features/export/settings";
import { RELEASES, REPOSITORY } from "@/lib/about";
import { combo, COMMANDS, keysOf, showKeys } from "@/lib/commands";
import type { Info } from "@/lib/document";
import { call } from "@/lib/engine";
import { browse, pickFiles, pickFolder, reveal } from "@/lib/platform";
import { parseFps, showFps } from "@/lib/time";
import { bytes, cn } from "@/lib/utils";
import { askYes } from "@/stores/ask";
import { cancelJob, job, useJobs } from "@/stores/jobs";
import { fetchCatalog, loadLibrary } from "@/stores/library";
import { configure } from "@/stores/player";
import { DEFAULTS, setSettings, type Settings as Values, useSettings } from "@/stores/settings";
import { attempt, report, toast } from "@/stores/toasts";
import { show, useUi } from "@/stores/ui";

const PAGES = [["general", "General"], ["look", "Appearance"], ["project", "New projects"], ["playback", "Preview and performance"], ["audio", "Sound devices"], ["library", "Library and downloads"], ["models", "Local AI"], ["shortcuts", "Shortcuts"], ["storage", "Storage"], ["about", "About and updates"]] as const;
const Row = ({ label, hint, children }: { label: string; hint?: React.ReactNode; children: React.ReactNode }) => (
  <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,17rem)] items-center gap-6 border-b py-2.5 last:border-0">
    <div><div>{label}</div>{hint && <div className="text-xs text-faint">{hint}</div>}</div>
    <div className="flex min-w-0 items-center justify-end gap-1.5">{children}</div>
  </div>
);
const set = (v: Partial<Values>) => void setSettings(v);
const SIZES = [["1920x1080", "1920 × 1080, widescreen"], ["3840x2160", "3840 × 2160, 4K"], ["1280x720", "1280 × 720"], ["1080x1920", "1080 × 1920, vertical"], ["1080x1080", "1080 × 1080, square"], ["1080x1350", "1080 × 1350, portrait"]].map(([value, label]) => ({ value: value!, label: label! }));

export function SettingsDialog() {
  const page = useUi((s) => s.page);
  const [info, setInfo] = useState<Info | null>(null);
  const loadInfo = () => void call<Info>("info").then(setInfo, report);
  useEffect(loadInfo, []);
  return (
    <Dialog open size="xl" onClose={() => show(null)} title="Settings">
      <div className="grid h-full grid-cols-[11.5rem_minmax(0,1fr)] gap-6">
        <nav aria-label="Settings" className="flex flex-col gap-0.5">
          {PAGES.map(([id, name]) => <button key={id} type="button" aria-current={page === id ? "page" : undefined} onClick={() => useUi.setState({ page: id })} className={cn("rounded px-2.5 py-1.5 text-left text-muted hover:text-foreground", page === id && "bg-raised font-medium text-foreground")}>{name}</button>)}
        </nav>
        <div className="min-w-0 overflow-y-auto pr-1">
          {page === "general" && <General info={info} again={loadInfo} />}
          {page === "look" && <Look />}
          {page === "project" && <Projects />}
          {page === "playback" && <Playback info={info} />}
          {page === "audio" && <Sound />}
          {page === "library" && <LibraryPage info={info} />}
          {page === "models" && <Models info={info} again={loadInfo} />}
          {page === "shortcuts" && <Shortcuts />}
          {page === "storage" && <Storage />}
          {page === "about" && <About info={info} />}
        </div>
      </div>
    </Dialog>
  );
}
function General({ info, again }: { info: Info | null; again: () => void }) {
  const s = useSettings();
  return (
    <>
      <Row label="Protect unsaved work every" hint="Written to the data folder of BakuEdit. Your project file only changes when you save.">
        <Select label="Interval" className="w-full" value={String(s.autosave)} onChange={(v) => set({ autosave: Number(v) })} options={[[15, "15 seconds"], [30, "30 seconds"], [60, "minute"], [180, "3 minutes"], [600, "10 minutes"]].map(([v, l]) => ({ value: String(v), label: String(l) }))} />
      </Row>
      <Row label="Export format" hint="The first choice in the export dialog"><Select label="Export format" className="w-full" value={s.exportFormat} onChange={(exportFormat) => set({ exportFormat })} options={FORMATS.map((f) => ({ value: f.id, label: f.name }))} /></Row>
      <Row label="Export with the graphics hardware" hint="Faster, but the files are larger at the same quality. Without a fitting encoder, the software one is used."><Switch label="Hardware export" checked={s.exportHardware} onCheckedChange={(exportHardware) => set({ exportHardware })} /></Row>
      <Row label="Language of the interface" hint="BakuEdit is only available in English so far."><Select label="Language" className="w-full" value="en" onChange={() => undefined} options={[{ value: "en", label: "English" }]} disabled /></Row>
      <Row label="Language of captions" hint="What is spoken in your videos"><Select label="Language of captions" className="w-full" value={s.captionLanguage} onChange={(captionLanguage) => set({ captionLanguage })} options={LANGUAGES} /></Row>
      <Folder label="FFmpeg" value={s.ffmpegDir} hint={info?.tools?.ffmpeg ? `Found: ${info.tools.ffmpeg}` : <span className="text-bad">Not found. BakuEdit needs FFmpeg to read and write media.</span>} onChange={(ffmpegDir) => void setSettings({ ffmpegDir }).then(again)} empty="Search automatically" />
    </>
  );
}
function Folder({ label, value, hint, onChange, empty }: { label: string; value: string; hint?: React.ReactNode; onChange: (v: string) => void; empty: string }) {
  return (
    <Row label={label} hint={hint}>
      <span className="min-w-0 flex-1 truncate text-right text-muted" title={value}>{value || empty}</span>
      <IconButton label={`Choose the folder for ${label}`} onClick={() => attempt(async () => { const f = await pickFolder(label); if (f) onChange(f); })}><FolderOpen /></IconButton>
      {value && <IconButton label={`Use the default folder for ${label}`} onClick={() => onChange("")}><RotateCcw /></IconButton>}
    </Row>
  );
}
function Look() {
  const s = useSettings();
  return (
    <>
      <Row label="Theme"><Select label="Theme" className="w-full" value={s.theme} onChange={(v) => set({ theme: v as Values["theme"] })} options={[{ value: "dark", label: "Dark" }, { value: "light", label: "Light" }, { value: "system", label: "Like the system" }]} /></Row>
      <Row label="Size of the text"><Select label="Size of the text" className="w-full" value={String(s.textScale)} onChange={(v) => set({ textScale: Number(v) })} options={[0.9, 1, 1.1, 1.25, 1.4].map((x) => ({ value: String(x), label: `${Math.round(x * 100)} %` }))} /></Row>
      <Row label="Stronger contrast" hint="Brighter text and clearer borders"><Switch label="Stronger contrast" checked={s.contrast} onCheckedChange={(contrast) => set({ contrast })} /></Row>
      <Row label="Less motion" hint="Turns off moving previews and transitions of the interface. The setting of the system counts as well."><Switch label="Less motion" checked={s.calm} onCheckedChange={(calm) => set({ calm })} /></Row>
      <Row label="Everything works with the keyboard" hint="Tab moves between areas, arrow keys change values, and Enter uses what is selected in the library."><Button onClick={() => useUi.setState({ page: "shortcuts" })}>See the shortcuts</Button></Row>
    </>
  );
}
function Projects() {
  const s = useSettings();
  const size = s.defaultSize.join("x");
  return (
    <>
      <Row label="Size"><Select label="Size" className="w-full" value={size} onChange={(v) => { const [w, h] = v.split("x").map(Number); set({ defaultSize: [w!, h!] }); }} options={SIZES.some((x) => x.value === size) ? SIZES : [...SIZES, { value: size, label: s.defaultSize.join(" × ") }]} /></Row>
      <Row label="Frames per second"><Select label="Frame rate" className="w-full" value={showFps(s.defaultFps)} onChange={(v) => { const f = parseFps(v); if (f) set({ defaultFps: f }); }} options={["23.976", "24", "25", "29.97", "30", "50", "59.94", "60"].map((x) => ({ value: x, label: x }))} /></Row>
      <Row label="Make proxies on import" hint="Small copies of large videos for smooth editing. The export always uses the originals."><Switch label="Make proxies on import" checked={s.autoProxy} onCheckedChange={(autoProxy) => set({ autoProxy })} /></Row>
      <Row label="For videos taller than"><Select label="For videos taller than" className="w-full" disabled={!s.autoProxy} value={String(s.proxyAbove)} onChange={(v) => set({ proxyAbove: Number(v) })} options={[720, 1080, 1440].map((x) => ({ value: String(x), label: `${x} pixels` }))} /></Row>
      <Row label="Height of the proxies"><Select label="Height of the proxies" className="w-full" value={String(s.proxyHeight)} onChange={(v) => set({ proxyHeight: Number(v) })} options={[360, 540, 720].map((x) => ({ value: String(x), label: `${x} pixels` }))} /></Row>
    </>
  );
}
function Playback({ info }: { info: Info | null }) {
  const s = useSettings();
  const put = (v: Partial<Values>) => void setSettings(v).then(() => configure());
  return (
    <>
      <Row label="Resolution of the preview" hint="A lower one plays complex timelines more smoothly."><Select label="Resolution of the preview" className="w-full" value={String(s.previewHeight)} onChange={(v) => put({ previewHeight: Number(v) })} options={[...[270, 360, 540, 720, 1080].map((x) => ({ value: String(x), label: `${x}p` })), { value: "0", label: "Full" }]} /></Row>
      <Row label="Decode with the graphics hardware" hint="Only while playing. It can save power with H.265, but is not always faster. Turn it off if pictures look wrong."><Switch label="Hardware decoding" checked={s.previewHardware} onCheckedChange={(previewHardware) => put({ previewHardware })} /></Row>
      <Row label="Memory for decoded pictures" hint="More memory makes jumping back and forth faster."><Select label="Memory" className="w-full" value={String(s.memoryMb)} onChange={(v) => put({ memoryMb: Number(v) })} options={[{ value: "0", label: "Automatic (512 MB)" }, ...[256, 1024, 2048, 4096].map((x) => ({ value: String(x), label: `${x} MB` }))]} /></Row>
      <Row label="Background tasks at the same time" hint={info ? `This computer has ${info.cores} processor cores.` : undefined}><Select label="Background tasks" className="w-full" value={String(s.workers)} onChange={(v) => set({ workers: Number(v) })} options={[{ value: "0", label: "Automatic" }, ...[1, 2, 4, 6, 8, 12].map((x) => ({ value: String(x), label: String(x) }))]} /></Row>
      <Row label="Graphics" hint={<>{info?.gpu ? `In use: ${info.gpu.name}, ${info.gpu.backend}${info.gpu.software ? ", drawn by the processor" : ""}` : <span className="text-bad">{info?.gpuError}</span>}. A change counts from the next start.</>}><Select label="Graphics" className="w-full" value={s.gpu} onChange={(v) => set({ gpu: v as Values["gpu"] })} options={[{ value: "", label: "Fastest" }, { value: "saving", label: "Saves power" }, { value: "software", label: "Without graphics card" }]} /></Row>
    </>
  );
}
function Sound() {
  const s = useSettings();
  const [d, setD] = useState<{ outputs: string[]; inputs: string[] } | null>(null);
  useEffect(() => void call<{ outputs: string[]; inputs: string[] }>("devices").then(setD, report), []);
  const list = (l: string[] | undefined, now: string) => [{ value: "", label: "Like the system" }, ...[...new Set([...(l ?? []), ...(now ? [now] : [])])].map((x) => ({ value: x, label: x }))];
  return (
    <>
      <Row label="Speakers"><Select label="Speakers" className="w-full" value={s.outputDevice} onChange={(outputDevice) => void setSettings({ outputDevice }).then(() => configure())} options={list(d?.outputs, s.outputDevice)} /></Row>
      <Row label="Microphone" hint="For voiceovers"><Select label="Microphone" className="w-full" value={s.inputDevice} onChange={(inputDevice) => set({ inputDevice })} options={list(d?.inputs, s.inputDevice)} /></Row>
      <Row label="Listening volume" hint="Does not change the export"><input type="range" aria-label="Listening volume" className="w-full" min={0} max={1} step={0.01} value={s.volume} onChange={(e) => void setSettings({ volume: Number(e.target.value) }).then(() => configure())} /></Row>
    </>
  );
}
function LibraryPage({ info }: { info: Info | null }) {
  const s = useSettings();
  const [url, setUrl] = useState(s.catalogUrl);
  const good = !url || /^https:\/\/.+/.test(url) || /^http:\/\/(localhost|127\.0\.0\.1)[:/]/.test(url);
  return (
    <>
      <div className="border-b py-2.5">
        <div>Address of an online library</div>
        <div className="mb-1.5 text-xs text-faint">A catalog.json file with sounds and packs. BakuEdit only loads it when you ask, and it sends nothing about you or your projects. How to host one is described in the documentation.</div>
        <div className="flex gap-1.5"><Input value={url} aria-label="Address of an online library" aria-invalid={!good} placeholder="https://…/catalog.json" onChange={(e) => setUrl(e.target.value)} /><Button disabled={!good || url === s.catalogUrl} onClick={() => set({ catalogUrl: url.trim() })}>Save</Button><Button disabled={!s.catalogUrl || url !== s.catalogUrl} onClick={() => void fetchCatalog()}>Load the list</Button></div>
        {!good && <p className="mt-1 text-xs text-bad">The address must start with https://.</p>}
      </div>
      <Row label="Ask before downloads larger than"><Select label="Ask before downloads" className="w-full" value={String(s.confirmDownloads)} onChange={(v) => set({ confirmDownloads: Number(v) })} options={[{ value: "1", label: "1 MB" }, { value: "10", label: "10 MB" }, { value: "50", label: "50 MB" }, { value: "200", label: "200 MB" }, { value: "0", label: "Never ask" }]} /></Row>
      <Folder label="Folder for downloaded sounds" value={s.libraryDir} hint="Files that are already installed stay in the old folder and keep working." empty={info ? "In the data folder" : ""} onChange={(libraryDir) => void setSettings({ libraryDir }).then(loadLibrary, report)} />
    </>
  );
}
function Models({ info, again }: { info: Info | null; again: () => void }) {
  const s = useSettings();
  const [list, setList] = useState<Model[]>([]);
  const [busy, setBusy] = useState<Record<string, number>>({});
  const jobs = useJobs((x) => x.list);
  const load = () => void call<Model[]>("models").then(setList, report);
  useEffect(load, []);
  const install = (m: Model["model"]) => void askYes(`Download ${m.name}?`, `${bytes(m.size)} from ${m.source}. License: ${m.license}. The file is checked and stays on this computer.`, "Download").then((ok) => ok && attempt(async () => {
    try {
      await job("modelInstall", { id: m.id }, (id) => setBusy((b) => ({ ...b, [m.id]: id })));
      toast(`${m.name} is ready.`, "ok");
    } finally {
      setBusy(({ [m.id]: _, ...b }) => b);
      load();
    }
  }));
  const group = (purpose: string, title: string, text: string) => (
    <section className="mb-5">
      <h3 className="font-medium">{title}</h3>
      <p className="mb-2 text-xs text-muted">{text}</p>
      <ul className="divide-y rounded border">
        {list.filter((m) => m.model.purpose === purpose).map(({ model: m, installed }) => {
          const j = jobs.find((x) => x.id === busy[m.id]);
          return (
            <li key={m.id} className="flex items-center gap-3 px-3 py-2">
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">{m.name}{installed && <Badge tone="ok">Installed</Badge>}</div>
                <div className="text-xs text-faint">{m.note}. {bytes(m.size)}, needs about {(m.memory / 1000).toFixed(1)} GB of memory. License: {m.license}. {m.source}.</div>
                {j && <div className="mt-1 h-1 overflow-hidden rounded bg-raised"><div className="h-full bg-accent" style={{ width: `${(j.progress ?? 0) * 100}%` }} /></div>}
              </div>
              {busy[m.id] !== undefined ? <Button size="sm" onClick={() => attempt(() => cancelJob(busy[m.id]!))}>Pause</Button> : installed ? <IconButton label={`Delete ${m.name}`} onClick={() => attempt(async () => (await call("modelRemove", { id: m.id }), load()))}><Trash2 /></IconButton> : (
                <>
                  <IconButton label={`Use a file that you have already for ${m.name}`} onClick={() => attempt(async () => { const [path] = await pickFiles("Choose the model file", [{ name: "Model", extensions: ["bin", "onnx"] }]); if (path) { await job("modelImport", { id: m.id, path }); load(); } })}><FolderInput /></IconButton>
                  <Button size="sm" onClick={() => install(m)}><Download />Download</Button>
                </>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
  return (
    <>
      <p className="mb-4 text-muted">These functions work without an account and without the internet. Nothing is downloaded before you press a button here. Steady shots, tracking, reframing, scene cuts, pauses and beats need no model.</p>
      {group("captions", "Captions from speech", "Larger models make fewer mistakes and take longer.")}
      <div className="mb-5 rounded border px-3">
        <Row label="whisper.cpp" hint={info?.whisper ? `Found: ${info.whisper}` : info?.os === "macos" ? "Not found. Install it with Homebrew: brew install whisper-cpp" : "Not found. Install whisper.cpp and choose its program whisper-cli here."}>
          <Button size="sm" onClick={() => attempt(async () => { const [p] = await pickFiles("Choose whisper-cli"); if (p) await setSettings({ whisperPath: p }).then(again); })}>Choose…</Button>
          <Button size="sm" onClick={again}>Look again</Button>
          {s.whisperPath && <IconButton label="Search automatically" onClick={() => void setSettings({ whisperPath: "" }).then(again)}><RotateCcw /></IconButton>}
        </Row>
      </div>
      {group("cutout", "Removing backgrounds", "Runs on the processor.")}
      <Folder label="Folder for models" value={s.modelsDir} empty="In the data folder" onChange={(modelsDir) => void setSettings({ modelsDir }).then(load)} />
    </>
  );
}
function Shortcuts() {
  const own = useSettings((s) => s.shortcuts);
  const [waiting, setWaiting] = useState<string | null>(null);
  const [q, setQ] = useState("");
  useEffect(() => {
    if (!waiting) return;
    const down = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setWaiting(null);
      const keys = combo(e);
      if (!keys) return;
      const other = COMMANDS.find((c) => c.id !== waiting && keysOf(c.id) === keys);
      if (other) toast(`${showKeys(keys)} is taken from “${other.name}”.`, "warn");
      set({ shortcuts: { ...useSettings.getState().shortcuts, ...(other ? { [other.id]: "" } : {}), [waiting]: keys } });
      setWaiting(null);
    };
    window.addEventListener("keydown", down, true);
    return () => window.removeEventListener("keydown", down, true);
  }, [waiting]);
  const groups = [...new Set(COMMANDS.map((c) => c.group))];
  return (
    <>
      <div className="mb-3 flex gap-1.5"><Input type="search" aria-label="Search shortcuts" placeholder="Search shortcuts" value={q} onChange={(e) => setQ(e.target.value)} /><Button disabled={!Object.keys(own).length} onClick={() => set({ shortcuts: {} })}>Reset all</Button></div>
      {groups.map((g) => {
        const list = COMMANDS.filter((c) => c.group === g && `${c.name} ${showKeys(keysOf(c.id))}`.toLowerCase().includes(q.toLowerCase()));
        return list.length > 0 && (
          <section key={g} className="mb-4">
            <h3 className="mb-1 text-xs font-medium text-muted">{g}</h3>
            <ul className="divide-y rounded border">
              {list.map((c) => (
                <li key={c.id} className="flex h-8 items-center gap-2 pr-1 pl-3">
                  <span className="flex-1">{c.name}</span>
                  <button type="button" aria-label={`Change the shortcut of ${c.name}`} onClick={() => setWaiting(c.id)} className={cn("h-6 min-w-20 rounded border bg-background px-2 text-xs", waiting === c.id && "border-accent text-accent")}>{waiting === c.id ? "Press keys…" : showKeys(keysOf(c.id)) || "None"}</button>
                  <IconButton size="tiny" label={`Reset the shortcut of ${c.name}`} disabled={own[c.id] === undefined} onClick={() => { const { [c.id]: _, ...rest } = own; set({ shortcuts: rest }); }}><RotateCcw /></IconButton>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </>
  );
}
const PARTS: { id: string; name: string; hint: string; clear: boolean }[] = [
  { id: "proxies", name: "Proxies", hint: "Small copies for editing. Videos play from the originals without them.", clear: true }, { id: "sound", name: "Decoded sound", hint: "Is made again when needed", clear: true }, { id: "strips", name: "Pictures in the timeline", hint: "Are made again when needed", clear: true }, { id: "thumbs", name: "Thumbnails", hint: "Are made again when needed", clear: true }, { id: "waves", name: "Waveforms", hint: "Are made again when needed", clear: true }, { id: "masks", name: "Cutouts", hint: "Projects with a removed background need them. They would have to be found again.", clear: true }, { id: "previews", name: "Previews of online sounds", hint: "Are loaded again when needed", clear: true }, { id: "covers", name: "Template pictures", hint: "Are made again when needed", clear: true },
  { id: "library", name: "Sound packs", hint: "Manage them under Packs", clear: false }, { id: "models", name: "AI models", hint: "Manage them under Local AI", clear: false }, { id: "recordings", name: "Recordings", hint: "Your own files. BakuEdit never deletes them.", clear: false }, { id: "stabilized", name: "Steadied videos", hint: "Projects use them.", clear: false }, { id: "backups", name: "Backups of projects", hint: "Earlier versions, the newest ones of each project", clear: false },
];
function Storage() {
  const s = useSettings();
  const [use, setUse] = useState<Record<string, number> | null>(null);
  const load = () => void call<Record<string, number>>("storage").then(setUse, report);
  useEffect(load, []);
  const clear = (what: string) => attempt(async () => (await call("storageClear", { what }), load()));
  const total = Object.values(use ?? {}).reduce((a, b) => a + b, 0);
  return (
    <>
      <div className="mb-2 flex items-center justify-between"><span>{use ? `${bytes(total)} in all` : "Measuring…"}</span><Button onClick={() => clear("all")}>Clear what can be made again</Button></div>
      <ul className="mb-4 divide-y rounded border">
        {PARTS.map((p) => (
          <li key={p.id} className="flex items-center gap-3 px-3 py-1.5">
            <div className="min-w-0 flex-1"><div>{p.name}</div><div className="text-xs text-faint">{p.hint}</div></div>
            <span className="tabular-nums">{use ? bytes(use[p.id] ?? 0) : ""}</span>
            {p.clear ? <Button size="sm" disabled={!use?.[p.id]} onClick={() => (p.id === "masks" ? void askYes("Delete the cutouts?", p.hint, "Delete", true).then((ok) => ok && clear(p.id)) : clear(p.id))}>Clear</Button> : <span className="w-12.5" />}
          </li>
        ))}
      </ul>
      <Row label="Largest size of the cache" hint="The oldest files are removed at the next start."><Select label="Largest size of the cache" className="w-full" value={String(s.cacheLimit)} onChange={(v) => set({ cacheLimit: Number(v) })} options={[5, 10, 20, 50, 100, 200].map((x) => ({ value: String(x), label: `${x} GB` }))} /></Row>
      <Folder label="Folder for the cache" value={s.cacheDir} empty="Like the system" hint="A fast drive with space is best." onChange={(cacheDir) => void setSettings({ cacheDir }).then(load)} />
    </>
  );
}
function About({ info }: { info: Info | null }) {
  if (!info) return null;
  const rows: [string, React.ReactNode][] = [["Version", info.version], ["System", `${info.os}, ${info.arch}, ${info.cores} cores`], ["Graphics", info.gpu ? `${info.gpu.name}, ${info.gpu.backend}` : info.gpuError], ["FFmpeg", info.tools?.version ?? info.tools?.ffmpeg ?? "Not found"], ["whisper.cpp", info.whisper ?? "Not found"], ["Data", <Where key="d" path={info.data} />], ["Cache", <Where key="c" path={info.cache} />]];
  return (
    <>
      <dl className="selectable grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-1.5 border-b pb-4">{rows.map(([k, v]) => <div key={k} className="contents"><dt className="text-muted">{k}</dt><dd className="min-w-0 break-words">{v}</dd></div>)}</dl>
      <Row label="Updates" hint="BakuEdit does not look for updates by itself. The page opens in your browser."><Button onClick={() => attempt(() => browse(RELEASES))}><ExternalLink />Open the releases</Button></Row>
      <Row label="Source code" hint="Open source under the MIT license"><Button onClick={() => attempt(() => browse(REPOSITORY))}><ExternalLink />Open the repository</Button></Row>
      <Row label="All settings" hint="Projects, sounds and models stay."><Button onClick={() => void askYes("Reset all settings?", "Folders, shortcuts and preferences go back to how they were at first.", "Reset", true).then((ok) => ok && set({ ...DEFAULTS }))}>Reset</Button></Row>
      <p className="pt-3 text-xs text-faint">No telemetry. BakuEdit connects to the internet only for a library, a model or a page that you open.</p>
    </>
  );
}
const Where = ({ path }: { path: string }) => <button type="button" className="text-left underline decoration-faint" onClick={() => attempt(() => reveal(path))}>{path}</button>;
