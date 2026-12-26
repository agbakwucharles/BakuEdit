import { Camera, ChevronFirst, ChevronLast, Crop, Expand, Frame, Gauge, Grid2x2, Move, Pause, Play, Ratio, Repeat, ScanLine, Shrink, Square, SquareSplitHorizontal, StepBack, StepForward, TriangleAlert, Volume2, VolumeX, ZoomIn } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button, IconButton, Input, Menu, Tip } from "@/components/ui";
import { type Mode, Overlay, useBoxes } from "@/features/preview/Overlay";
import { zone } from "@/lib/drag";
import { command, hint } from "@/lib/commands";
import { insert, needsClip } from "@/lib/insert";
import { setFullscreen } from "@/lib/platform";
import { SHAPES, shaped, shapeOf } from "@/lib/shape";
import { parseTimecode, timecode } from "@/lib/time";
import { clamp, cn } from "@/lib/utils";
import { configure, seek, setLoop, setPlain, setRate, stream, usePlayer } from "@/stores/player";
import { duration, edit, useProject } from "@/stores/project";
import { setSettings, useSettings } from "@/stores/settings";
import { report } from "@/stores/toasts";
import { show, useUi } from "@/stores/ui";
import type { Project } from "@/types/project";

const HEIGHTS = [[270, "Quarter"], [360, "360 lines"], [540, "540 lines"], [720, "720 lines"], [1080, "1080 lines"], [0, "Full"]] as const;
const RATES = [0.25, 0.5, 1, 1.5, 2, 4];

export function Preview() {
  const project = useProject((s) => s.project)!;
  const { width: pw, height: ph } = project.settings;
  const canvas = useRef<HTMLCanvasElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 640, h: 360 });
  const [zoom, setZoom] = useState(0);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [mode, setMode] = useState<Mode>("transform");
  const [full, setFull] = useState(false);
  const [over, setOver] = useState(false);
  const { safeAreas, region } = useUi((s) => s);
  const height = useSettings((s) => s.previewHeight);
  const boxes = useBoxes();

  useEffect(() => stream(canvas.current!), []);
  useEffect(() => {
    void configure();
  }, [height]);
  useEffect(() => {
    const el = stage.current!;
    const o = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    o.observe(el);
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) setZoom((z) => clamp((z || 1) * Math.exp(-e.deltaY * 0.008), 0.1, 8));
      else setPan((p) => ({ x: p.x - e.deltaX, y: p.y - e.deltaY }));
    };
    el.addEventListener("wheel", wheel, { passive: false });
    const off = zone(el, {
      over: () => (setOver(true), true),
      drop: (d) => {
        setOver(false);
        insert(d, needsClip(d) ? { clip: useProject.getState().selection[0] } : {}).catch(report);
      },
      leave: () => setOver(false),
    });
    return () => {
      o.disconnect();
      el.removeEventListener("wheel", wheel);
      off();
    };
  }, []);
  const toggleFull = () => {
    setFull(!full);
    void setFullscreen(!full);
  };
  useEffect(() => {
    if (!full) return;
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      setFull(false);
      void setFullscreen(false);
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, [full]);

  const room = full ? 0 : 28;
  const fit = Math.min((size.w - room) / pw, (size.h - room) / ph);
  const k = zoom ? zoom * fit : fit;
  const [w, h] = [Math.max(1, pw * k), Math.max(1, ph * k)];
  const [ox, oy] = zoom > 1 ? [clamp(pan.x, -w / 2, w / 2), clamp(pan.y, -h / 2, h / 2)] : [0, 0];
  return (
    <section aria-label="Preview" className={cn("flex min-h-0 min-w-0 flex-1 flex-col bg-background", full && "fixed inset-0 z-50 bg-black")}>
      {!full && <Tools p={project} mode={mode} setMode={setMode} zoom={zoom} setZoom={(z) => (setZoom(z), setPan({ x: 0, y: 0 }))} />}
      <div ref={stage} className={cn("relative min-h-0 flex-1 overflow-hidden bg-[#08080a]", over && "ring-2 ring-accent ring-inset")}>
        <div className="absolute" style={{ left: size.w / 2 - w / 2 + ox, top: size.h / 2 - h / 2 + oy, width: w, height: h }}>
          <canvas ref={canvas} role="img" aria-label="Picture at the playhead" className="size-full bg-black" />
          {safeAreas && <Safe w={w} h={h} />}
          {!full && <Overlay boxes={boxes} w={w} h={h} mode={mode} />}
        </div>
        {region && (
          <div className="absolute inset-x-0 top-2 flex justify-center">
            <p className="rounded border bg-surface px-3 py-1.5 shadow-lg">Draw a frame around what should be followed.</p>
          </div>
        )}
        <State />
      </div>
      <Transport p={project} full={full} toggleFull={toggleFull} />
    </section>
  );
}

function Safe({ w, h }: { w: number; h: number }) {
  const box = (s: number) => <rect x={(w * (1 - s)) / 2} y={(h * (1 - s)) / 2} width={w * s} height={h * s} fill="none" stroke="#ffffff90" strokeDasharray={s > 0.85 ? undefined : "5 4"} />;
  return (
    <svg className="pointer-events-none absolute inset-0" width={w} height={h} aria-hidden>
      {box(0.9)}
      {box(0.8)}
      <path d={`M${w / 3} 0V${h}M${(w * 2) / 3} 0V${h}M0 ${h / 3}H${w}M0 ${(h * 2) / 3}H${w}`} stroke="#ffffff30" />
      <path d={`M${w / 2 - 8} ${h / 2}h16M${w / 2} ${h / 2 - 8}v16`} stroke="#ffffff90" />
    </svg>
  );
}

/** What the engine has to say about the picture */
function State() {
  const status = usePlayer((s) => s.status);
  const plain = usePlayer((s) => s.plain);
  const w = [...(status?.error ? [status.error] : []), ...(status?.warnings ?? [])];
  return (
    <>
      <div className="absolute bottom-2 left-2 flex max-w-[70%] flex-col items-start gap-1">
        {plain && <span className="rounded bg-black/70 px-1.5 py-0.5 text-xs text-white">Without effects</span>}
        {!!status?.preparing && <span role="status" className="rounded bg-black/70 px-1.5 py-0.5 text-xs text-white">Preparing the sound…</span>}
        {w.slice(0, 2).map((x) => <span key={x} role="alert" className="flex items-start gap-1 rounded bg-black/80 px-1.5 py-0.5 text-xs text-white"><TriangleAlert className="mt-0.5 size-3 shrink-0 text-warn" aria-hidden />{x}</span>)}
      </div>
    </>
  );
}

function Time({ p }: { p: Project }) {
  const time = usePlayer((s) => s.time);
  const [text, setText] = useState<string | null>(null);
  const commit = () => {
    const t = text === null ? undefined : parseTimecode(p.settings.fps, text);
    if (t !== undefined) seek(t);
    setText(null);
  };
  return (
    <span className="flex min-w-0 items-center gap-1 text-xs whitespace-nowrap text-faint tabular-nums">
      <Input aria-label="Position" title="Position. Type a time such as 12, 1:05 or 00:00:12:10." value={text ?? timecode(p.settings.fps, time)} onFocus={(e) => (setText(timecode(p.settings.fps, time)), e.target.select())} onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => (e.key === "Enter" && e.currentTarget.blur(), e.key === "Escape" && (setText(null), e.currentTarget.blur()))} className="h-6 w-26 shrink-0 px-1.5 text-center font-mono text-foreground" />
      <span className="truncate max-[1100px]:hidden">/ {timecode(p.settings.fps, duration())}</span>
    </span>
  );
}

const MODES: { id: Mode; name: string; icon: React.ReactNode }[] = [
  { id: "transform", name: "Move, scale and rotate", icon: <Move /> },
  { id: "crop", name: "Crop", icon: <Crop /> },
  { id: "corners", name: "Perspective", icon: <Frame /> },
];
const Bar = () => <i className="mx-1 h-4 w-px shrink-0 bg-border" />;
function Tools({ p, mode, setMode, zoom, setZoom }: { p: Project; mode: Mode; setMode: (m: Mode) => void; zoom: number; setZoom: (z: number) => void }) {
  const plain = usePlayer((s) => s.plain);
  const previewHeight = useSettings((s) => s.previewHeight);
  const safe = useUi((s) => s.safeAreas);
  const shape = shapeOf(p.settings);
  return (
    <div className="flex h-8 shrink-0 items-center gap-0.5 overflow-hidden border-b bg-surface px-2">
      <div role="group" aria-label="Handles" className="flex gap-0.5">
        {MODES.map((m) => <IconButton key={m.id} size="tiny" label={m.name} aria-pressed={mode === m.id} onClick={() => setMode(m.id)}>{m.icon}</IconButton>)}
      </div>
      <Bar />
      <Menu align="start" trigger={<Button variant="ghost" size="sm" aria-label="Shape of the picture"><Ratio />{shape?.name ?? "Own shape"}</Button>} items={[...SHAPES.map((x) => ({ label: x.name, checked: x === shape, onSelect: () => edit("Change the shape", (q) => ({ ...q, settings: { ...q.settings, ...shaped(q.settings, x.ratio) } })) })), { label: "Own size…", separated: true, onSelect: () => show("project") }]} />
      <Menu align="start" trigger={<Button variant="ghost" size="sm" aria-label="Quality of the preview"><ScanLine />{HEIGHTS.find((x) => x[0] === previewHeight)?.[1] ?? previewHeight}</Button>} items={HEIGHTS.map(([v, label]) => ({ label, checked: v === previewHeight, onSelect: () => void setSettings({ previewHeight: v }) }))} />
      <Menu align="start" trigger={<Button variant="ghost" size="sm" aria-label="Size of the picture"><ZoomIn />{zoom ? `${Math.round(zoom * 100)} %` : "Fit"}</Button>} items={[[0, "Fit"], [0.5, "50 % of fit"], [1.5, "150 %"], [2, "200 %"], [4, "400 %"]].map(([z, label]) => ({ label: String(label), checked: zoom === z, onSelect: () => setZoom(Number(z)) }))} />
      <span className="flex-1" />
      <IconButton size="tiny" label={hint("before")} aria-pressed={plain} onClick={() => setPlain(!plain)}><SquareSplitHorizontal /></IconButton>
      <IconButton size="tiny" label={hint("safeAreas")} aria-pressed={safe} onClick={command("safeAreas").run}><Grid2x2 /></IconButton>
      <IconButton size="tiny" label={hint("still")} onClick={command("still").run}><Camera /></IconButton>
    </div>
  );
}
function Transport({ p, full, toggleFull }: { p: Project; full: boolean; toggleFull: () => void }) {
  const { playing, loop, rate, status } = usePlayer((s) => s);
  const volume = useSettings((s) => s.volume);
  const [last, setLast] = useState(1);
  const run = (id: string) => command(id).run;
  const setVolume = (v: number) => {
    if (v) setLast(v);
    void setSettings({ volume: v }).then(configure);
  };
  return (
    <div className="grid h-10 shrink-0 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2 overflow-hidden border-t bg-surface px-2">
      <Time p={p} />
      <div className="flex items-center gap-0.5">
        <IconButton label={hint("start")} onClick={run("start")}><ChevronFirst /></IconButton>
        <IconButton label={hint("prevFrame")} onClick={run("prevFrame")}><StepBack /></IconButton>
        <Tip text={hint("play")}>
          <Button variant="primary" size="icon" className="size-8 rounded-full [&_svg]:size-4" aria-label={playing ? "Pause" : "Play"} onClick={run("play")}>{playing ? <Pause /> : <Play />}</Button>
        </Tip>
        <IconButton label={hint("nextFrame")} onClick={run("nextFrame")}><StepForward /></IconButton>
        <IconButton label={hint("end")} onClick={run("end")}><ChevronLast /></IconButton>
        <IconButton label={hint("stop")} onClick={run("stop")}><Square /></IconButton>
        <IconButton label={`${hint("loop")}. With a range set, only the range repeats.`} aria-pressed={loop} onClick={() => setLoop(!loop)}><Repeat /></IconButton>
      </div>
      <div className="flex min-w-0 items-center justify-end gap-0.5">
        {status && status.dropped > 0 && playing && <Tip text="Pictures that were left out to stay in time. A lower preview quality or proxies help."><span className="flex items-center gap-1 text-xs text-warn"><Gauge className="size-3" aria-hidden />{status.dropped}</span></Tip>}
        <Menu align="start" trigger={<Button variant="ghost" size="sm" aria-label="Speed of the playback">{Math.round(rate * 100) / 100}×</Button>} items={RATES.map((r) => ({ label: `${r}×`, checked: r === rate, onSelect: () => setRate(r) }))} />
        <IconButton label={volume ? "Mute the preview" : "Turn the sound on"} onClick={() => setVolume(volume ? 0 : last)}>{volume ? <Volume2 /> : <VolumeX />}</IconButton>
        <input type="range" aria-label="Volume of the preview" min={0} max={1} step={0.05} value={volume} onChange={(e) => setVolume(Number(e.target.value))} className="w-14 max-[1200px]:hidden" />
        <IconButton label={full ? "Leave full screen (Esc)" : "Full screen"} onClick={toggleFull}>{full ? <Shrink /> : <Expand />}</IconButton>
      </div>
    </div>
  );
}
