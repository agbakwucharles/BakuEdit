import { useRef } from "react";
import { Button, Checkbox } from "@/components/ui";
import { Group, Line, Num, Range, useFocus } from "@/features/inspector/controls";
import { track } from "@/lib/drag";
import { clock, seconds } from "@/lib/time";
import { clamp, round } from "@/lib/utils";
import { change, edit, settle, useProject } from "@/stores/project";
import { usePlayer } from "@/stores/player";
import * as ops from "@/timeline/ops";
import type { RampPoint } from "@/types/project";

const SPEEDS = [0.1, 0.25, 0.5, 0.75, 1, 1.5, 2, 4, 8];
const RAMPS: { name: string; ramp: RampPoint[] }[] = [
  { name: "Slow middle", ramp: [{ at: 0, speed: 2 }, { at: 0.35, speed: 2 }, { at: 0.45, speed: 0.4 }, { at: 0.65, speed: 0.4 }, { at: 0.75, speed: 2 }, { at: 1, speed: 2 }] },
  { name: "Fast middle", ramp: [{ at: 0, speed: 0.6 }, { at: 0.3, speed: 0.6 }, { at: 0.45, speed: 4 }, { at: 0.6, speed: 4 }, { at: 0.75, speed: 0.6 }, { at: 1, speed: 0.6 }] },
  { name: "Speed up", ramp: [{ at: 0, speed: 0.5 }, { at: 1, speed: 3 }] },
  { name: "Slow down", ramp: [{ at: 0, speed: 3 }, { at: 1, speed: 0.5 }] },
  { name: "Pulse", ramp: [{ at: 0, speed: 0.5 }, { at: 0.2, speed: 3 }, { at: 0.4, speed: 0.5 }, { at: 0.6, speed: 3 }, { at: 0.8, speed: 0.5 }, { at: 1, speed: 3 }] },
];
export function SpeedTab() {
  const { clip, media } = useFocus();
  const ids = useProject((s) => s.selection);
  const time = usePlayer((s) => s.time);
  const inside = time > clip.start && time < ops.end(clip);
  const set = (v: number, merge?: string) => edit("Speed", (p, seq) => ops.setSpeed(p, seq, ids, clamp(v, 0.05, 20)), { merge });
  const ramp = (r: RampPoint[] | undefined, merge?: string) => edit("Speed ramp", (p, seq) => ops.setRamp(p, seq, clip.id, r), { merge });
  if (clip.freeze)
    return (
      <Group title="Still picture">
        <p className="text-muted">This clip holds one picture of the video.</p>
        <Button size="sm" onClick={() => change("Play again", (c) => void (c.freeze = false))}>Let it play again</Button>
      </Group>
    );
  return (
    <>
      <Group title="Speed">
        <Line label="Speed">
          <Range label="Speed" min={-3} max={3} step={0.05} neutral={0} value={Math.log2(clip.speed)} onChange={(v) => set(round(2 ** v, 3), "speed")} onDone={settle} />
          <Num label="Speed in percent" value={clip.speed * 100} min={5} max={2000} digits={1} unit="%" className="w-18" onChange={(v) => set(v / 100, "speed")} onDone={settle} />
        </Line>
        <Line label="Length"><span className="tabular-nums">{clock(seconds(clip.duration), 2)}</span></Line>
        <div className="flex flex-wrap gap-1">{SPEEDS.map((s) => <Button key={s} size="sm" aria-pressed={Math.abs(clip.speed - s) < 0.001} className="aria-pressed:border-accent" onClick={() => set(s)}>{s}×</Button>)}</div>
        <p className="text-xs text-faint">Later clips on the track move along.</p>
        <Checkbox checked={clip.reversed} onCheckedChange={(v) => change("Reverse", (c) => void (c.reversed = v === true))}>Play backwards</Checkbox>
        {media?.hasAudio && <Checkbox checked={clip.preservePitch} onCheckedChange={(v) => change("Keep the pitch", (c) => void (c.preservePitch = v === true))}>Keep the pitch of the sound</Checkbox>}
      </Group>
      {(media?.kind === "video" || clip.kind === "sequence") && (
        <Group title="Speed over time" open={!!clip.ramp?.length}>
          <Ramp value={clip.ramp} onChange={(r) => ramp(r, "ramp")} />
          <div className="flex flex-wrap gap-1">{RAMPS.map((r) => <Button key={r.name} size="sm" onClick={() => ramp(r.ramp)}>{r.name}</Button>)}<Button size="sm" disabled={!clip.ramp?.length} onClick={() => ramp(undefined)}>Constant</Button></div>
          <p className="text-xs text-faint">Click to add a point, drag it, double-click to remove it. These speeds multiply the one above, and the clip gets shorter or longer.</p>
        </Group>
      )}
      {media?.kind === "video" && <Group title="Freeze"><Button size="sm" disabled={!inside} onClick={() => edit("Freeze frame", (p, seq) => ops.freezeAt(p, seq, clip.id, time))}>Hold the picture at the playhead for 2 s</Button></Group>}
    </>
  );
}
/** Speed on a scale from a tenth to ten times */
function Ramp({ value, onChange }: { value?: RampPoint[]; onChange: (r: RampPoint[]) => void }) {
  const svg = useRef<SVGSVGElement>(null);
  const [W, H] = [260, 120];
  const pts = value?.length ? value : [{ at: 0, speed: 1 }, { at: 1, speed: 1 }];
  const y = (s: number) => H / 2 - (Math.log10(s) * H) / 2;
  const at = (e: { clientX: number; clientY: number }): RampPoint => {
    const r = svg.current!.getBoundingClientRect();
    return { at: clamp((e.clientX - r.left) / r.width, 0, 1), speed: round(10 ** (1 - (2 * clamp(e.clientY - r.top, 0, r.height)) / r.height), 2) };
  };
  const place = (l: RampPoint[], i: number, p: RampPoint) => l.map((q, j) => (j === i ? { at: i === 0 || i === l.length - 1 ? q.at : round(clamp(p.at, l[i - 1]!.at + 0.01, l[i + 1]!.at - 0.01)), speed: clamp(p.speed, 0.1, 10) } : q));
  const down = (e: React.PointerEvent) => {
    const p = at(e);
    let list = pts;
    let i = pts.findIndex((q) => Math.hypot((q.at - p.at) * W, y(q.speed) - y(p.speed)) < 10);
    if (i < 0) {
      i = pts.findIndex((q) => q.at > p.at);
      if (i <= 0) return;
      list = [...pts.slice(0, i), p, ...pts.slice(i)];
      onChange(list);
    }
    track(e, (_x, _y, m) => onChange(place(list, i, at(m))), settle);
  };
  return (
    <svg ref={svg} viewBox={`0 0 ${W} ${H}`} className="w-full touch-none rounded border bg-background" onPointerDown={down} aria-label="Speed over time">
      {[0.25, 0.5, 1, 2, 4].map((s) => <g key={s}><path d={`M0 ${y(s)}H${W}`} stroke={s === 1 ? "var(--strong)" : "var(--border)"} /><text x={3} y={y(s) - 2} fontSize={8} fill="var(--faint)">{s}×</text></g>)}
      <path d={pts.map((p, i) => `${i ? "L" : "M"}${p.at * W} ${y(p.speed)}`).join("")} fill="none" stroke="var(--accent)" strokeWidth={2} />
      {pts.map((p, i) => (
        <circle key={i} cx={p.at * W} cy={y(p.speed)} r={5} fill="var(--foreground)" tabIndex={0} role="slider" aria-label={`Speed at ${Math.round(p.at * 100)} percent`} aria-valuenow={p.speed}
          onDoubleClick={() => i > 0 && i < pts.length - 1 && onChange(pts.filter((_, j) => j !== i))}
          onKeyDown={(e) => {
            const k = { ArrowUp: 1.1, ArrowDown: 1 / 1.1 }[e.key];
            const d = { ArrowLeft: -0.02, ArrowRight: 0.02 }[e.key];
            if (!k && !d) return;
            e.preventDefault();
            e.stopPropagation();
            onChange(place(pts, i, { at: p.at + (d ?? 0), speed: round(p.speed * (k ?? 1), 2) }));
          }} />
      ))}
    </svg>
  );
}
