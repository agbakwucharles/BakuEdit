import { useEffect, useMemo, useRef } from "react";
import { ContextMenu } from "@/components/ui";
import { labelStep, surface, toTime } from "@/features/timeline/draw";
import { track } from "@/lib/drag";
import { SECOND, clock, fps, snapToFrame, timecode } from "@/lib/time";
import { beatTimes } from "@/lib/tools";
import { askText } from "@/stores/ask";
import { seek } from "@/stores/player";
import { edit } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { toPx, useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Marker, Project, Sequence } from "@/types/project";

const COLORS = ["#eab308", "#ef4444", "#22c55e", "#3b82f6", "#a855f7"];

export function Ruler({ p, s, width }: { p: Project; s: Sequence; width: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const { zoom, scroll } = useUi((x) => x);
  const theme = useSettings((x) => `${x.theme}${x.contrast}`);
  const beats = useMemo(() => beatTimes(p, s.id), [p, s.id]);
  useEffect(() => {
    const g = ref.current && surface(ref.current, width, 26);
    if (!g || !ref.current) return;
    const css = getComputedStyle(ref.current);
    const [text, line] = [css.getPropertyValue("--faint"), css.getPropertyValue("--strong")];
    const rate = fps(p.settings.fps);
    const step = labelStep(zoom, rate);
    const small = step / (step >= 1 ? 5 : Math.max(1, Math.round(step * rate)));
    g.font = `10px ${css.fontFamily}`;
    if (s.inPoint !== undefined || s.outPoint !== undefined) {
      const [a, b] = [toPx(s.inPoint ?? 0, zoom) - scroll, toPx(s.outPoint ?? ops.lengthOf(s), zoom) - scroll];
      g.fillStyle = "rgb(234 179 8 / 0.25)";
      g.fillRect(a, 0, b - a, 26);
    }
    g.fillStyle = line;
    for (let t = Math.floor(scroll / zoom / small) * small; t * zoom - scroll < width; t += small) g.fillRect(Math.round(t * zoom - scroll), 21, 1, 5);
    for (let i = Math.floor(scroll / zoom / step); i * step * zoom - scroll < width; i++) {
      const x = Math.round(i * step * zoom - scroll);
      g.fillStyle = line;
      g.fillRect(x, 14, 1, 12);
      g.fillStyle = text;
      g.fillText(step >= 1 ? clock(i * step) : timecode(p.settings.fps, i * step * SECOND + 1).slice(step >= 1 ? 0 : 3), x + 4, 12);
    }
    g.fillStyle = "#3fcf78";
    for (const b of beats) {
      const x = toPx(b, zoom) - scroll;
      if (x > -1 && x < width) g.fillRect(x, 22, 1.5, 4);
    }
  }, [p.settings.fps, s, zoom, scroll, width, beats, theme]);

  const down = (e: React.PointerEvent) => {
    const box = e.currentTarget.getBoundingClientRect();
    const go = (x: number) => {
      const u = useUi.getState();
      let t = toTime(x - box.left + u.scroll, u.zoom);
      if (u.snapping) t += ops.snapBy([t], ops.snapPoints(p, s.id, new Set()), toTime(7, u.zoom)).by;
      seek(t);
    };
    if (e.button !== 0) return;
    go(e.clientX);
    track(e, (_x, _y, m) => go(m.clientX));
  };
  return (
    <div className="relative h-6.5 shrink-0 cursor-col-resize overflow-hidden border-b bg-surface" onPointerDown={down} data-ruler>
      <canvas ref={ref} className="absolute inset-0" style={{ width, height: 26 }} aria-hidden />
      {(s.markers ?? []).map((m) => <Flag key={m.id} m={m} p={p} s={s} x={toPx(m.time, zoom) - scroll} />)}
    </div>
  );
}

function Flag({ m, p, s, x }: { m: Marker; p: Project; s: Sequence; x: number }) {
  if (x < -20 || x > 20000) return null;
  const set = (label: string, v: Partial<Marker>, merge?: string) => edit(label, (q, seq) => ops.setMarker(q, seq, { id: m.id, ...v }), { merge });
  const drag = (e: React.PointerEvent) => {
    const start = m.time;
    track(e, (dx) => void set("Move marker", { time: Math.max(0, snapToFrame(p.settings.fps, start + toTime(dx, useUi.getState().zoom))) }, `marker${m.id}${start}`), (moved) => !moved && seek(m.time));
  };
  return (
    <ContextMenu
      items={() => [
        { label: "Rename…", onSelect: () => void askText("Rename the marker", m.label).then((label) => label !== null && set("Rename marker", { label })) },
        { label: "Color", items: COLORS.map((color, i) => ({ label: ["Yellow", "Red", "Green", "Blue", "Violet"][i]!, icon: <i className="size-3 rounded-full" style={{ background: color }} />, onSelect: () => void set("Marker color", { color }) })) },
        { label: "Delete", danger: true, onSelect: () => edit("Delete marker", (q, seq) => ops.removeMarkers(q, seq, [m.id])) },
        { label: "Delete all markers", danger: true, onSelect: () => edit("Delete markers", (q, seq) => ops.removeMarkers(q, seq, (s.markers ?? []).map((y) => y.id))) },
      ]}
    >
      <button type="button" aria-label={`Marker ${m.label || clock(m.time / SECOND, 1)}`} onPointerDown={drag} onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && seek(m.time)} className="absolute top-3.5 z-10 flex h-3 -translate-x-1 cursor-grab items-center" style={{ left: x }}>
        <svg width="9" height="12" viewBox="0 0 9 12" aria-hidden>
          <path d="M0 0 H9 V7 L4.5 12 L0 7 Z" fill={m.color} />
        </svg>
        {m.label && <span className="ml-1 rounded-[3px] bg-raised px-1 text-[10px] leading-3 whitespace-nowrap">{m.label}</span>}
      </button>
    </ContextMenu>
  );
}
