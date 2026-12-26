import { Headphones, VolumeX, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { IconButton, Switch } from "@/components/ui";
import { cn, clamp } from "@/lib/utils";
import { usePlayer } from "@/stores/player";
import { edit, settle, useProject } from "@/stores/project";
import { setLayout } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Project, Track } from "@/types/project";

const db = (v: number) => (v > 0.00001 ? 20 * Math.log10(v) : -100);
/** Fader position 0 to 1 for a factor. Unity sits at three quarters. */
const toFader = (v: number) => (v <= 0 ? 0 : clamp(0.75 * Math.pow(v, 0.4), 0, 1));
const fromFader = (x: number) => (x <= 0.001 ? 0 : Math.pow(x / 0.75, 2.5));
const showDb = (v: number) => (v <= 0.0001 ? "−∞" : db(v).toFixed(1).replace("-", "−"));

/** Two bars that fall slowly, with the highest value of the last moments and a light for overload */
function Meter({ id, name }: { id: string; name: string }) {
  const peak = usePlayer((s) => s.status?.peaks[id]);
  const playing = usePlayer((s) => s.playing);
  const level = useRef<[number, number]>([-60, -60]);
  const top = useRef({ v: -60, at: 0 });
  const [over, setOver] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const value = useRef<[number, number]>([0, 0]);
  useEffect(() => {
    value.current = playing && peak ? peak : [0, 0];
  }, [playing, peak]);
  useEffect(() => {
    let frame = 0;
    let last = performance.now();
    const draw = (now: number) => {
      const c = canvas.current;
      const g = c?.getContext("2d");
      const dt = (now - last) / 1000;
      last = now;
      if (c && g) {
        const [w, h] = [c.width, c.height];
        g.clearRect(0, 0, w, h);
        const y = (d: number) => h - clamp((d + 60) / 63, 0, 1) * h;
        value.current.forEach((v, i) => {
          const d = db(v);
          level.current[i] = Math.max(d, level.current[i]! - 26 * dt);
          if (d > top.current.v || now - top.current.at > 1500) top.current = { v: d, at: now };
          if (v > 1) setOver(true);
          const x = i * (w / 2 + 1);
          const l = level.current[i]!;
          for (const [from, to, color] of [[-60, -12, "#3fcf78"], [-12, -3, "#eab308"], [-3, 3, "#ef4444"]] as const) {
            if (l <= from) break;
            g.fillStyle = color;
            g.fillRect(x, y(Math.min(l, to)), w / 2 - 1, y(from) - y(Math.min(l, to)));
          }
        });
        if (top.current.v > -59) {
          g.fillStyle = "#a3a3ad";
          g.fillRect(0, y(top.current.v), w, 1);
        }
      }
      if (playing || level.current[0]! > -60 || level.current[1]! > -60) frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, [playing]);
  return (
    <div className="flex flex-col items-center gap-0.5">
      <button type="button" aria-label={over ? `${name} was too loud. Reset` : `${name}: no overload`} title={over ? "Too loud. Click to reset." : "Lights up when the level is too high"} onClick={() => setOver(false)} className={cn("h-1.5 w-3.5 rounded-sm", over ? "bg-bad" : "bg-raised")} />
      <canvas ref={canvas} width={14} height={110} role="img" aria-label={`Level of ${name}`} className="min-h-0 flex-1 rounded-sm bg-[#08080a]" style={{ width: 14 }} />
    </div>
  );
}
function Fader({ value, name, onChange }: { value: number; name: string; onChange: (v: number) => void }) {
  return <input type="range" aria-label={`Volume of ${name}`} aria-valuetext={`${showDb(value)} dB`} min={0} max={1} step={0.005} value={toFader(value)} onChange={(e) => onChange(fromFader(Number(e.target.value)))} onDoubleClick={() => onChange(1)} onPointerUp={settle} title="Double-click for 0 dB" className="fader min-h-0 w-5 flex-1 [direction:rtl] [writing-mode:vertical-lr]" />;
}
function Strip({ t }: { t: Track }) {
  const set = (label: string, v: Partial<Track>, merge?: string) => edit(label, (p, seq) => ops.setTrack(p, seq, t.id, v), { merge });
  return (
    <div role="group" aria-label={t.name} className="flex w-19 shrink-0 flex-col items-center gap-1 border-r px-1.5 py-1.5">
      <span className="w-full truncate text-center text-xs" title={t.name}>{t.name}</span>
      <input type="range" aria-label={`Balance of ${t.name}`} title="Balance. Double-click for the middle." min={-1} max={1} step={0.05} value={t.pan} onChange={(e) => set("Balance", { pan: Number(e.target.value) }, `pan ${t.id}`)} onDoubleClick={() => set("Balance", { pan: 0 })} onPointerUp={settle} className="w-14" />
      <div className="flex min-h-0 flex-1 gap-1.5"><Fader value={t.volume} name={t.name} onChange={(volume) => set("Track volume", { volume }, `volume ${t.id}`)} /><Meter id={t.id} name={t.name} /></div>
      <span className="text-[10px] text-muted tabular-nums">{showDb(t.volume)} dB</span>
      <div className="flex">
        <IconButton size="tiny" label={t.muted ? `Turn ${t.name} on` : `Mute ${t.name}`} aria-pressed={t.muted} onClick={() => set("Mute track", { muted: !t.muted })}><VolumeX /></IconButton>
        <IconButton size="tiny" label={t.solo ? "End solo" : `Hear only ${t.name}`} aria-pressed={t.solo} onClick={() => set("Solo", { solo: !t.solo })}><Headphones /></IconButton>
      </div>
      {t.duck && <span className="text-[10px] text-warn" title="Becomes quieter while another track plays">Ducks</span>}
    </div>
  );
}
export function Mixer({ p, seq }: { p: Project; seq: string }) {
  const tracks = ops.sequence(p, seq).tracks.filter((t) => t.kind === "audio" || t.kind === "video" || t.kind === "overlay");
  const { masterVolume, limiter } = p.settings;
  const set = (label: string, v: Partial<Project["settings"]>, merge?: string) => edit(label, (q) => ({ ...q, settings: { ...q.settings, ...v } }), { merge });
  const none = useProject((s) => !s.project);
  if (none) return null;
  return (
    <section aria-label="Mixer" className="flex h-full min-w-0 flex-col border-l bg-surface">
      <div className="flex h-8 shrink-0 items-center border-b pr-1 pl-3"><span className="flex-1 font-medium">Mixer</span><IconButton label="Close the mixer" onClick={() => setLayout({ showMixer: false })}><X /></IconButton></div>
      <div className="flex min-h-0 flex-1 overflow-x-auto">
        {[...tracks].reverse().map((t) => <Strip key={t.id} t={t} />)}
        <div role="group" aria-label="Master" className="sticky right-0 ml-auto flex w-22 shrink-0 flex-col items-center gap-1 border-l bg-raised px-1.5 py-1.5">
          <span className="text-xs font-medium">Master</span>
          <span className="flex h-4 items-center gap-1 text-[10px] text-muted">Limiter<Switch label="Limiter: keeps peaks below −1 dB" checked={limiter} onCheckedChange={(v) => set("Limiter", { limiter: v })} className="scale-75" /></span>
          <div className="flex min-h-0 flex-1 gap-1.5"><Fader value={masterVolume} name="the whole mix" onChange={(v) => set("Master volume", { masterVolume: v }, "master")} /><Meter id="master" name="the whole mix" /></div>
          <span className="text-[10px] text-muted tabular-nums">{showDb(masterVolume)} dB</span>
        </div>
      </div>
    </section>
  );
}
