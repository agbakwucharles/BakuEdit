import { FolderOpen, Save, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Badge, Button, Checkbox, Dialog, Field, IconButton, Input, Select } from "@/components/ui";
import { can, canClear, canEmbed, type Capabilities, CODECS, estimate, type ExportSettings, type Look, formatOf, FORMATS, SOCIAL } from "@/features/export/settings";
import { call } from "@/lib/engine";
import { launch, pickFolder, pickSave, reveal } from "@/lib/platform";
import { clock, parseFps, seconds, showFps } from "@/lib/time";
import { bytes, cn, extension, fileName, folderOf, joinPath, message, plural, safeName } from "@/lib/utils";
import { askText } from "@/stores/ask";
import { active, isCancelled, job, useJobs } from "@/stores/jobs";
import { removePreset, savePreset, usePresets } from "@/stores/presets";
import { synced, useProject } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { attempt, report, toast } from "@/stores/toasts";
import { show, useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Project } from "@/types/project";

const HEIGHTS = [480, 720, 1080, 1440, 2160];
const RATES = ["24", "25", "30", "50", "60"];
const QUALITY = [{ q: 45, name: "Small file" }, { q: 60, name: "Good" }, { q: 72, name: "High" }, { q: 88, name: "Very high" }];
const LEVELS = [{ value: "", label: "As mixed" }, { value: "-14", label: "−14 LUFS, most platforms" }, { value: "-16", label: "−16 LUFS, podcasts" }, { value: "-23", label: "−23 LUFS, television" }];
const even = (n: number) => Math.max(16, Math.round(n / 2) * 2);
interface Report { path: string; size: number; frames: number; duration: number; seconds: number; fps: number; encoder: string; extra: string[] }

export function ExportDialog() {
  const { project, seq } = useProject((s) => s);
  return project && <Form p={project} seq={seq} />;
}
/** The settings of the last export of this session, so that a second try does not start from scratch */
let last: { id: string; s: ExportSettings } | null = null;
function Form({ p, seq }: { p: Project; seq: string }) {
  const cfg = useSettings();
  const presets = usePresets((s) => s.list).filter((x) => x.kind === "export");
  const [caps, setCaps] = useState<Capabilities | null>(null);
  const root = ops.sequence(p, seq);
  const length = ops.lengthOf(root);
  const hasCaptions = root.tracks.some((t) => t.kind === "caption" && !t.hidden && t.clips.length > 0);
  const credits = p.media.some((m) => m.asset?.attribution);
  const [s, setS] = useState<ExportSettings>(() => {
    // Without the path, so that an earlier file is not replaced unasked
    if (last?.id === p.id) return { ...last.s, path: "" };
    const f = formatOf(cfg.exportFormat);
    return { path: "", format: f.id, video: f.video[0] ?? "h264", audio: f.audio[0] ?? "aac", width: even(p.settings.width), height: even(p.settings.height), fps: p.settings.fps, quality: 72, bitrate: 0, audioBitrate: 256, hardware: cfg.exportHardware, transparent: false, start: null, end: null, captions: "burn", loudness: null, attribution: credits };
  });
  const [ranged, setRanged] = useState(root.inPoint !== undefined && root.outPoint !== undefined);
  const [rate, setRate] = useState(showFps(s.fps));
  const [warning, setWarning] = useState<string | null>(null);
  useEffect(() => {
    call<Capabilities>("capabilities").then(setCaps, (e: unknown) => setWarning(message(e)));
  }, []);
  const f = formatOf(s.format);
  const set = (v: Partial<ExportSettings>) => setS((x) => ({ ...x, ...v }));
  /** Changes the format and whatever does not fit it any more. */
  const pickFormat = (id: string, keep: Partial<ExportSettings> = {}) => setS((x) => {
    const n = formatOf(id);
    const y = { ...x, ...keep, format: id };
    if (n.video.length && !n.video.includes(y.video)) y.video = n.video.find((v) => can(caps, v)) ?? n.video[0]!;
    if (n.audio.length && !n.audio.includes(y.audio)) y.audio = n.audio[0]!;
    if (!canClear(y)) y.transparent = false;
    if (!canEmbed(y) && y.captions === "embed") y.captions = "burn";
    if (x.path && id !== x.format) y.path = id === "png" ? x.path.replace(/\.[^.\\/]+$/, "") : `${x.path.replace(/\.[^.\\/]+$/, "")}.${id}`;
    if (id === "gif" && x.format !== "gif") Object.assign(y, { fps: { num: 15, den: 1 }, width: even(Math.min(640, y.width)), height: even((Math.min(640, y.width) * y.height) / y.width) });
    return y;
  });
  const use = (l: Look) => {
    const { side, aspect, ...rest } = l;
    const [aw, ah] = aspect ?? [p.settings.width, p.settings.height];
    const size = side ? (aw >= ah ? { width: even(side), height: even((side * ah) / aw) } : { height: even(side), width: even((side * aw) / ah) }) : {};
    pickFormat(rest.format ?? s.format, { bitrate: 0, ...rest, ...size });
    if (rest.fps) setRate(showFps(rest.fps));
  };
  const range = ranged && root.inPoint !== undefined && root.outPoint !== undefined ? [root.inPoint, root.outPoint] : null;
  const span = range ? range[1]! - range[0]! : length;
  const size = estimate(s, span);
  const shape = Math.abs(s.width / s.height - p.settings.width / p.settings.height) > 0.01;
  const hard = caps?.hardware.some((h) => h.startsWith(`${s.video}_`));
  const choose = async () => {
    const name = s.path ? fileName(s.path) : `${safeName(p.name)}${s.format === "png" ? "" : `.${s.format}`}`;
    if (s.format === "png") {
      const d = await pickFolder("Folder for the pictures");
      if (d) set({ path: joinPath(d, name.replace(/\.[^.]+$/, "")) });
      return;
    }
    const path = await pickSave("Export", name, { name: f.name, extensions: [s.format] });
    if (path) set({ path });
  };
  const go = () => attempt(async () => {
    const fps = parseFps(rate);
    if (!fps) return toast("Enter a frame rate from 1 to 240.", "warn");
    const settings: ExportSettings = { ...s, fps, start: range?.[0] ?? null, end: range?.[1] ?? null };
    last = { id: p.id, s: settings };
    await synced();
    // The dialog closes, and the export goes on in the background.
    const done = job<Report>("export", { project: p, sequence: seq, settings });
    show(null);
    useJobs.setState({ open: true });
    done.then((r) => toast(`${fileName(r.path)} is ready: ${bytes(r.size)}${r.extra.length ? `, and ${plural(r.extra.length, "more file")}` : ""}.`, "ok", { label: "Show", run: () => attempt(() => reveal(r.path)) }), (e: unknown) => !isCancelled(e) && report(e));
  });
  const queued = useJobs((x) => x.list.filter((j) => j.kind === "export" && active(j)).length);
  return (
    <Dialog
      open
      size="xl"
      onClose={() => show(null)}
      title="Export"
      description={`“${p.name}”${root.id !== p.root ? `, sequence ${root.name}` : ""}`}
      footer={
        <>
          <p className="mr-auto self-center text-muted">{clock(seconds(span), 1)}{size !== undefined && <> · about {bytes(size)}</>}{queued > 0 && ` · ${plural(queued, "export")} before this one`}</p>
          <Button onClick={() => show(null)}>Cancel</Button>
          <Button variant="primary" disabled={!s.path || !length || (f.video.length > 0 && !can(caps, s.video))} onClick={go}>{queued ? "Add to the queue" : "Export"}</Button>
        </>
      }
    >
      <div className="grid grid-cols-[14rem_minmax(0,1fr)] gap-6">
        <div className="flex flex-col gap-1">
          <h3 className="mb-1 text-xs font-medium text-muted">For</h3>
          {SOCIAL.map((x) => <button key={x.id} type="button" onClick={() => use(x.look)} className="rounded px-2 py-1 text-left hover:bg-raised"><span className="block">{x.name}</span><span className="text-xs text-faint">{x.note}</span></button>)}
          <div className="mt-3 mb-1 flex items-center justify-between"><h3 className="text-xs font-medium text-muted">Your presets</h3><IconButton size="tiny" label="Save these settings as a preset" onClick={() => void askText("Save the export settings").then((n) => n && attempt(async () => { const { path: _p, start: _s, end: _e, ...body } = s; await savePreset("export", n, { export: { ...body, fps: parseFps(rate) ?? s.fps } }); }))}><Save /></IconButton></div>
          {presets.map((x) => <div key={x.id} className="flex items-center"><button type="button" className="min-w-0 flex-1 truncate rounded px-2 py-1 text-left hover:bg-raised" onClick={() => use(x.body.export as Look)}>{x.name}</button><IconButton size="tiny" label={`Delete ${x.name}`} onClick={() => attempt(() => removePreset(x.id))}><Trash2 /></IconButton></div>)}
          {!presets.length && <p className="px-2 text-xs text-faint">None yet</p>}
        </div>
        <div className="flex min-w-0 flex-col gap-4">
          {warning && <p role="alert" className="rounded border border-bad/50 bg-bad/10 px-3 py-2">{warning}</p>}
          <Field label={s.format === "png" ? "Folder" : "File"}>
            <span className="flex gap-1.5"><Input readOnly value={s.path} placeholder="Choose where to save it" aria-label="Path of the export" onClick={() => !s.path && attempt(choose)} /><Button onClick={() => attempt(choose)}><FolderOpen />Choose…</Button></span>
          </Field>
          <div>
            <span className="text-xs font-medium text-muted">Format</span>
            <div role="radiogroup" aria-label="Format" className="mt-1 flex flex-wrap gap-1">{FORMATS.map((x) => <button key={x.id} type="button" role="radio" aria-checked={s.format === x.id} title={x.hint} onClick={() => pickFormat(x.id)} className={cn("h-7 rounded border px-2.5", s.format === x.id ? "border-accent bg-raised" : "text-muted hover:text-foreground")}>{x.name}</button>)}</div>
            <p className="mt-1 text-xs text-faint">{f.hint}</p>
          </div>
          {f.kind !== "audio" && (
            <div className="grid grid-cols-3 gap-3">
              <Pick label="Size"><Select label="Size" value={HEIGHTS.find((h) => same(p, h, s)) ? String(HEIGHTS.find((h) => same(p, h, s))) : "own"} onChange={(v) => v !== "own" && set(scaled(p, Number(v)))} options={[...HEIGHTS.map((h) => ({ value: String(h), label: h === 2160 ? "4K" : `${h}p` })), { value: "own", label: "Own size" }]} /></Pick>
              <Pick label="Width and height"><span className="flex items-center gap-1"><Side label="Width" value={s.width} onChange={(width) => set({ width })} />×<Side label="Height" value={s.height} onChange={(height) => set({ height })} /></span></Pick>
              <Pick label="Frames per second"><span className="flex gap-1"><Select className="flex-1" label="Frame rate" value={RATES.includes(rate) ? rate : "own"} onChange={(v) => v !== "own" && setRate(v)} options={[...RATES.map((r) => ({ value: r, label: r })), { value: "own", label: "Own" }]} /><Input aria-label="Own frame rate" className="w-16" value={rate} onChange={(e) => setRate(e.target.value)} /></span></Pick>
            </div>
          )}
          {shape && f.kind !== "audio" && <p className="-mt-2 text-xs text-warn">This has another shape than the project ({p.settings.width} × {p.settings.height}). The picture gets bars. To fill the frame, change the size of the project instead.</p>}
          {f.video.length > 0 && (
            <div className="grid grid-cols-3 gap-3">
              <Pick label="Video codec"><Select label="Video codec" value={s.video} onChange={(video) => setS((x) => { const y = { ...x, video }; return canClear(y) ? y : { ...y, transparent: false }; })} options={f.video.map((v) => ({ value: v, label: `${CODECS[v]!.name}${can(caps, v) ? "" : ", not in this FFmpeg"}` }))} /></Pick>
              {s.video !== "prores" && <Pick label="Rate"><Select label="Rate control" value={s.bitrate ? "rate" : "quality"} onChange={(v) => set({ bitrate: v === "rate" ? 12000 : 0 })} options={[{ value: "quality", label: "Constant quality" }, { value: "rate", label: "Fixed bitrate" }]} /></Pick>}
              {s.bitrate > 0 && s.video !== "prores" ? <Pick label="kbit/s"><Side label="Bitrate" value={s.bitrate} min={100} max={400000} onChange={(bitrate) => set({ bitrate })} /></Pick> : (
                <Pick label={`Quality ${s.quality}`}><input type="range" aria-label="Quality" min={1} max={100} value={s.quality} onChange={(e) => set({ quality: Number(e.target.value) })} className="mt-1.5 accent-accent-solid" /></Pick>
              )}
              {!s.bitrate && s.video !== "prores" && <div className="col-span-3 -mt-1 flex gap-1">{QUALITY.map((q) => <Button key={q.q} size="sm" aria-pressed={s.quality === q.q} className="aria-pressed:border-accent" onClick={() => set({ quality: q.q })}>{q.name}</Button>)}</div>}
            </div>
          )}
          {f.kind !== "picture" && (
            <div className="grid grid-cols-3 gap-3">
              {f.audio.length > 0 && <Pick label="Sound"><Select label="Audio codec" value={s.audio} onChange={(audio) => set({ audio })} options={f.audio.map((v) => ({ value: v, label: CODECS[v]!.name }))} /></Pick>}
              {!["wav", "flac"].includes(s.format) && !["none", "pcm", "flac"].includes(f.audio.length ? s.audio : "") && <Pick label="Sound quality"><Select label="Audio bitrate" value={String(s.audioBitrate)} onChange={(v) => set({ audioBitrate: Number(v) })} options={[...new Set([96, 128, 160, 192, 256, 320, 384, s.audioBitrate])].sort((a, b) => a - b).map((x) => ({ value: String(x), label: `${x} kbit/s` }))} /></Pick>}
              {(f.kind === "audio" || s.audio !== "none") && <Pick label="Loudness"><Select label="Loudness" value={s.loudness === null ? "" : String(s.loudness)} onChange={(v) => set({ loudness: v ? Number(v) : null })} options={LEVELS} /></Pick>}
            </div>
          )}
          {hasCaptions && f.kind !== "audio" && <Pick label="Captions"><Select label="Captions" className="w-80" value={s.captions} onChange={(v) => set({ captions: v as ExportSettings["captions"] })} options={[{ value: "burn", label: "Part of the picture" }, ...(canEmbed(s) ? [{ value: "embed", label: "Track that viewers can turn on" }] : []), { value: "sidecar", label: "Separate SRT file" }, { value: "none", label: "Leave out" }]} /></Pick>}
          <div className="flex flex-col gap-2">
            {["h264", "hevc", "av1"].includes(s.video) && f.video.length > 0 && <Checkbox checked={s.hardware && !!hard} disabled={!hard} onCheckedChange={(v) => set({ hardware: v === true })}>Use the encoder of the graphics hardware <span className="text-faint">{hard ? `(${caps!.hardware.filter((h) => h.startsWith(`${s.video}_`)).join(", ")}): faster, larger files` : caps ? "(none works for this codec here)" : ""}</span></Checkbox>}
            {canClear(s) && f.kind !== "audio" && <Checkbox checked={s.transparent} onCheckedChange={(v) => set({ transparent: v === true })}>Keep the background transparent</Checkbox>}
            {root.inPoint !== undefined && root.outPoint !== undefined && <Checkbox checked={ranged} onCheckedChange={(v) => setRanged(v === true)}>Only the marked range, {clock(seconds(root.inPoint), 1)} to {clock(seconds(root.outPoint), 1)}</Checkbox>}
            {p.media.some((m) => m.asset) && <Checkbox checked={s.attribution} onCheckedChange={(v) => set({ attribution: v === true })}>Write a text file with credits and licenses {credits && <Badge tone="warn">Some of the media requires credit</Badge>}</Checkbox>}
          </div>
          <p className="text-xs text-faint">The size is an estimate. Noise and fast motion need more.</p>
        </div>
      </div>
    </Dialog>
  );
}
const scaled = (p: Project, h: number) => {
  // “1080p” means the short side, so that tall videos keep their shape.
  const { width: w, height } = p.settings;
  const k = h / Math.min(w, height);
  return { width: even(w * k), height: even(height * k) };
};
const same = (p: Project, h: number, s: ExportSettings) => {
  const x = scaled(p, h);
  return x.width === s.width && x.height === s.height;
};
const Pick = ({ label, children }: { label: string; children: React.ReactNode }) => <div className="flex min-w-0 flex-col gap-1"><span className="text-xs font-medium text-muted">{label}</span>{children}</div>;
export function Side({ label, value, onChange, min = 16, max = 8192 }: { label: string; value: number; onChange: (v: number) => void; min?: number; max?: number }) {
  return <Input key={value} aria-label={label} inputMode="numeric" defaultValue={value} className="min-w-0 tabular-nums" onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} onBlur={(e) => {
    const v = Math.round(Number(e.target.value));
    if (Number.isFinite(v) && v >= min && v <= max) onChange(max === 8192 ? even(v) : v);
    else e.target.value = String(value);
  }} />;
}

interface Past { project: string; path: string; at: number; exists: boolean; info: Partial<Report> & { name?: string } }
export function ExportHistory() {
  const [list, setList] = useState<Past[] | null>(null);
  const id = useProject((s) => s.project?.name);
  const [mine, setMine] = useState(!!id);
  const open = useUi((s) => s.modal === "exports");
  useEffect(() => {
    if (open) call<Past[]>("exports").then(setList, report);
  }, [open]);
  const shown = useMemo(() => list?.filter((x) => !mine || x.project === id), [list, mine, id]);
  return (
    <Dialog open size="lg" onClose={() => show(null)} title="Earlier exports">
      {id && <Checkbox className="mb-3" checked={mine} onCheckedChange={(v) => setMine(v === true)}>Only this project</Checkbox>}
      <ul className="flex flex-col divide-y rounded border">
        {shown?.map((x) => (
          <li key={`${x.path}${x.at}`} className="flex items-center gap-3 px-3 py-2">
            <div className="min-w-0 flex-1"><div className="truncate font-medium" title={x.path}>{fileName(x.path)}</div><div className="truncate text-xs text-faint">{[new Date(x.at).toLocaleString(), x.info.size !== undefined && bytes(x.info.size), x.info.duration !== undefined && clock(x.info.duration), x.info.encoder, folderOf(x.path)].filter(Boolean).join(" · ")}</div></div>
            {x.exists ? <><Button size="sm" onClick={() => attempt(() => launch(x.path))} disabled={!extension(x.path)}>Play</Button><Button size="sm" onClick={() => attempt(() => reveal(x.path))}>Show</Button></> : <span className="text-xs text-faint">Moved or deleted</span>}
          </li>
        ))}
      </ul>
      {shown?.length === 0 && <p className="py-6 text-center text-muted">Nothing was exported yet.</p>}
    </Dialog>
  );
}
