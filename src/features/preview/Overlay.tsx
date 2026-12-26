import { useCallback, useEffect, useRef, useState } from "react";
import { call } from "@/lib/engine";
import { track } from "@/lib/drag";
import { read, write } from "@/lib/props";
import { clamp } from "@/lib/utils";
import { usePlayer } from "@/stores/player";
import { edit, here, pick, select, settle, synced, useProject } from "@/stores/project";
import { useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Clip, Ticks } from "@/types/project";

type P = [number, number];
interface Box { clip: string; track: string; locked: boolean; corners: [P, P, P, P]; anchor: P; size: P }

/** Outlines from the engine for the current moment. They follow every change. */
export function useBoxes(): Box[] {
  const [boxes, set] = useState<Box[]>([]);
  const project = useProject((s) => s.project);
  const seq = useProject((s) => s.seq);
  const time = usePlayer((s) => s.time);
  const playing = usePlayer((s) => s.playing);
  const state = useRef({ busy: false, again: false });
  useEffect(() => {
    if (playing || !project) return;
    const s = state.current;
    s.again = true;
    if (s.busy) return;
    s.busy = true;
    void (async () => {
      while (s.again) {
        s.again = false;
        await new Promise((r) => setTimeout(r, 15));
        await synced();
        const b = await call<Box[]>("boxes", { time: usePlayer.getState().time }).catch(() => null);
        if (b) set(b);
      }
      s.busy = false;
    })();
  }, [project, seq, time, playing]);
  return playing ? [] : boxes;
}
const inside = ([x, y]: P, c: P[]) => {
  let on = false;
  for (let i = 0, j = c.length - 1; i < c.length; j = i++) {
    const [[xi, yi], [xj, yj]] = [c[i]!, c[j]!];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) on = !on;
  }
  return on;
};
const mid = (a: P, b: P): P => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
const sub = (a: P, b: P): P => [a[0] - b[0], a[1] - b[1]];
const dot = (a: P, b: P) => a[0] * b[0] + a[1] * b[1];
const len = (a: P) => Math.hypot(a[0], a[1]);

export type Mode = "transform" | "crop" | "corners";
/** Handles on the picture. `w` and `h` are the size of the picture on the screen. */
export function Overlay({ boxes, w, h, mode }: { boxes: Box[]; w: number; h: number; mode: Mode }) {
  const selection = useProject((s) => s.selection);
  const region = useUi((s) => s.region);
  const [guide, setGuide] = useState<{ x?: number; y?: number }>({});
  const ref = useRef<SVGSVGElement>(null);
  const px = useCallback((p: P): P => [p[0] * w, p[1] * h], [w, h]);
  const box = boxes.find((b) => selection.includes(b.clip) && !b.locked);
  const at = (e: { clientX: number; clientY: number }): P => {
    const r = ref.current!.getBoundingClientRect();
    return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
  };

  /** Runs `f` for each move, always from the clip as it was at the beginning. */
  const change = (e: React.PointerEvent, id: string, label: string, f: (c: Clip, old: Clip, t: Ticks, d: P, m: PointerEvent) => void) => {
    const { p, seq, s } = here();
    const old = ops.findClip(s, id)?.clip;
    if (!old) return;
    const t = clamp(usePlayer.getState().time - old.start, 0, old.duration - 1);
    const start = at(e);
    track(e, (_x, _y, m) => edit(label, () => ops.update(p, seq, [id], (c) => f(c, old, t, sub(at(m), start), m)), { merge: `${label}${e.timeStamp}` }), () => {
      setGuide({});
      settle();
    });
  };
  const move = (e: React.PointerEvent, b: Box) =>
    change(e, b.clip, "Move layer", (c, old, t, d, m) => {
      let [dx, dy] = m.shiftKey ? (Math.abs(d[0] * w) > Math.abs(d[1] * h) ? [d[0], 0] : [0, d[1]]) : d;
      const g: { x?: number; y?: number } = {};
      if (!m.altKey) {
        // The middle and the edges of the layer snap to those of the canvas.
        const xs = [mid(b.corners[0], b.corners[2])[0], Math.min(...b.corners.map((q) => q[0])), Math.max(...b.corners.map((q) => q[0]))];
        const ys = [mid(b.corners[0], b.corners[2])[1], Math.min(...b.corners.map((q) => q[1])), Math.max(...b.corners.map((q) => q[1]))];
        const near = (list: number[], by: number, size: number, stops: number[]) => list.flatMap((v) => stops.map((q) => [q - v - by, q] as const)).filter(([o]) => Math.abs(o) * size < 6).sort((a, z) => Math.abs(a[0]) - Math.abs(z[0]))[0];
        const [sx, sy] = [near([xs[0]!], dx, w, [0.5]) ?? near(xs.slice(1), dx, w, [0, 1]), near([ys[0]!], dy, h, [0.5]) ?? near(ys.slice(1), dy, h, [0, 1])];
        if (sx && !(m.shiftKey && !dx)) [dx, g.x] = [dx + sx[0], sx[1]];
        if (sy && !(m.shiftKey && !dy)) [dy, g.y] = [dy + sy[0], sy[1]];
      }
      setGuide(g);
      write(c, "x", read(old, "x", t) + dx, t);
      write(c, "y", read(old, "y", t) + dy, t);
    });
  const scale = (e: React.PointerEvent, b: Box) => {
    const a = px(b.anchor);
    const p0 = px(at(e));
    const r0 = Math.max(4, len(sub(p0, a)));
    change(e, b.clip, "Scale layer", (c, old, t, d) => {
      const r = dot(sub([p0[0] + d[0] * w, p0[1] + d[1] * h], a), sub(p0, a)) / r0;
      write(c, "scale", clamp(read(old, "scale", t) * Math.max(0.01, r / r0), 0.01, 20), t);
    });
  };
  const stretch = (e: React.PointerEvent, b: Box, side: "x" | "y", corner: P) => {
    const a = px(b.anchor);
    const p0 = px(corner);
    const r0 = Math.max(4, len(sub(p0, a)));
    const key = side === "x" ? "scaleX" : "scaleY";
    change(e, b.clip, "Stretch layer", (c, old, t, d) => {
      const r = dot(sub([p0[0] + d[0] * w, p0[1] + d[1] * h], a), sub(p0, a)) / r0;
      write(c, key, clamp(read(old, key, t) * Math.max(0.01, r / r0), 0.01, 20), t);
    });
  };
  const turn = (e: React.PointerEvent, b: Box) => {
    const a = px(b.anchor);
    const p0 = px(at(e));
    const start = Math.atan2(p0[1] - a[1], p0[0] - a[0]);
    change(e, b.clip, "Rotate layer", (c, old, t, d, m) => {
      const now = Math.atan2(p0[1] + d[1] * h - a[1], p0[0] + d[0] * w - a[0]);
      let v = read(old, "rotation", t) + (((((now - start) * 180) / Math.PI + 540) % 360) - 180);
      const step = m.shiftKey ? 15 : 90;
      const near = Math.round(v / step) * step;
      if (m.shiftKey || Math.abs(near - v) < 2) v = near;
      write(c, "rotation", Math.round(v * 10) / 10, t);
    });
  };
  const crop = (e: React.PointerEvent, b: Box, side: number) => {
    const [tl, tr, , bl] = b.corners.map(px) as [P, P, P, P];
    const [ux, uy] = [sub(tr, tl), sub(bl, tl)];
    change(e, b.clip, "Crop", (c, old, t, d) => {
      const v: P = [d[0] * w, d[1] * h];
      const keys = ["cropT", "cropR", "cropB", "cropL"] as const;
      const k = keys[side]!;
      const [now, other] = [read(old, k, t), read(old, keys[(side + 2) % 4]!, t)];
      const axis = side % 2 ? ux : uy;
      // Shares of what is visible become shares of the whole layer.
      const by = (dot(v, axis) / Math.max(1, dot(axis, axis))) * (1 - now - other);
      const flipped = side % 2 ? old.transform.flipH : old.transform.flipV;
      write(c, k, clamp(now + (side === 0 || side === 3 ? by : -by) * (flipped ? -1 : 1), 0, 0.99 - other), t);
    });
  };
  const pin = (e: React.PointerEvent, b: Box, i: number) => {
    const [tl, tr, , bl] = b.corners.map(px) as [P, P, P, P];
    const [ux, uy] = [sub(tr, tl), sub(bl, tl)];
    change(e, b.clip, "Perspective", (c, old, _t, d) => {
      const v: P = [d[0] * w, d[1] * h];
      const q = [...(old.transform.corners ?? [0, 0, 0, 0, 0, 0, 0, 0])];
      q[i * 2]! += dot(v, ux) / Math.max(1, dot(ux, ux));
      q[i * 2 + 1]! += dot(v, uy) / Math.max(1, dot(uy, uy));
      c.transform.corners = q.map((x) => clamp(x, -2, 2));
    });
  };

  const down = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    const p = at(e);
    if (useUi.getState().region) {
      track(e, (_x, _y, m) => {
        const q = at(m);
        useUi.setState({ region: { x: (p[0] + q[0]) / 2, y: (p[1] + q[1]) / 2, w: Math.abs(q[0] - p[0]), h: Math.abs(q[1] - p[1]) } });
      });
      return;
    }
    const under = boxes.filter((b) => inside(p, b.corners) && !b.locked);
    // Alt reaches the layer below the selected one.
    const i = under.findIndex((b) => selection.includes(b.clip));
    const hit = e.altKey ? under[(i + 1) % Math.max(1, under.length)] : i >= 0 ? under[i] : under[0];
    if (!hit) return select([]);
    if (!selection.includes(hit.clip)) pick(hit.clip, { add: e.shiftKey });
    move(e, hit);
  };
  const line = (c: P[]) => c.map((q) => px(q).join(",")).join(" ");
  const c = box?.corners.map(px) as [P, P, P, P] | undefined;
  const top = c && mid(c[0], c[1]);
  const up: P | undefined = c && top && (() => { const v = sub(top, mid(c[2], c[3])); const l = Math.max(1, len(v)); return [top[0] + (v[0] / l) * 22, top[1] + (v[1] / l) * 22]; })();
  const angle = c ? (Math.atan2(c[1][1] - c[0][1], c[1][0] - c[0][0]) * 180) / Math.PI : 0;
  const knob = (p: P, key: string, cursor: string, down: (e: React.PointerEvent) => void, title: string, round = false) => (
    <g key={key} onPointerDown={down} style={{ cursor }}>
      <title>{title}</title>
      <circle cx={p[0]} cy={p[1]} r={11} fill="transparent" />
      {round ? <circle cx={p[0]} cy={p[1]} r={5} fill="#fff" stroke="#cf2222" strokeWidth={1.5} /> : <rect x={p[0] - 4} y={p[1] - 4} width={8} height={8} rx={1.5} transform={`rotate(${angle} ${p[0]} ${p[1]})`} fill="#fff" stroke="#cf2222" strokeWidth={1.5} />}
    </g>
  );
  return (
    <svg ref={ref} className="absolute inset-0 overflow-visible" width={w} height={h} onPointerDown={down} style={{ cursor: region ? "crosshair" : undefined }} aria-hidden>
      <rect width={w} height={h} fill="transparent" />
      {boxes.filter((b) => selection.includes(b.clip) && b !== box).map((b) => <polygon key={b.clip} points={line(b.corners)} fill="none" stroke="#ff5c5c" strokeDasharray="4 3" pointerEvents="none" />)}
      {c && box && !region && (
        <>
          <polygon points={c.map((q) => q.join(",")).join(" ")} fill="transparent" stroke="#ff5c5c" strokeWidth={1.5} pointerEvents="none" />
          {mode === "transform" && (
            <>
              {top && up && <line x1={top[0]} y1={top[1]} x2={up[0]} y2={up[1]} stroke="#ff5c5c" />}
              {up && knob(up, "turn", "grab", (e) => turn(e, box), "Rotate. Shift: steps of 15°", true)}
              {c.map((q, i) => knob(q, `c${i}`, i % 2 ? "nesw-resize" : "nwse-resize", (e) => scale(e, box), "Scale"))}
              {knob(mid(c[1], c[2]), "r", "ew-resize", (e) => stretch(e, box, "x", mid(box.corners[1], box.corners[2])), "Width")}
              {knob(mid(c[0], c[3]), "l", "ew-resize", (e) => stretch(e, box, "x", mid(box.corners[0], box.corners[3])), "Width")}
              {knob(mid(c[2], c[3]), "b", "ns-resize", (e) => stretch(e, box, "y", mid(box.corners[2], box.corners[3])), "Height")}
            </>
          )}
          {mode === "crop" && [0, 1, 2, 3].map((i) => knob(mid(c[i]!, c[(i + 1) % 4]!), `k${i}`, i % 2 ? "ew-resize" : "ns-resize", (e) => crop(e, box, i), "Crop"))}
          {mode === "corners" && c.map((q, i) => knob(q, `p${i}`, "move", (e) => pin(e, box, i), "Move this corner", true))}
        </>
      )}
      {guide.x !== undefined && <line x1={guide.x * w} x2={guide.x * w} y1={0} y2={h} stroke="#eab308" pointerEvents="none" />}
      {guide.y !== undefined && <line y1={guide.y * h} y2={guide.y * h} x1={0} x2={w} stroke="#eab308" pointerEvents="none" />}
      {region && region.w > 0 && <rect x={(region.x - region.w / 2) * w} y={(region.y - region.h / 2) * h} width={region.w * w} height={region.h * h} fill="rgb(234 179 8 / 0.15)" stroke="#eab308" strokeWidth={2} />}
    </svg>
  );
}
