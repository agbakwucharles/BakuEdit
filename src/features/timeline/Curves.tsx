import { ClipboardPaste, Copy, CopyPlus, Save, Spline, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { keyframes } from "@/animations/evaluate";
import { easeName } from "@/animations/presets";
import { Button, IconButton, Tip } from "@/components/ui";
import { EasePicker, inside } from "@/features/inspector/controls";
import { track } from "@/lib/drag";
import { dropKeys, keysAt, pathName, putKey } from "@/lib/props";
import { frame, seconds, snapToFrame } from "@/lib/time";
import { beatTimes } from "@/lib/tools";
import { clamp, cn, round } from "@/lib/utils";
import { askText } from "@/stores/ask";
import { seek, usePlayer } from "@/stores/player";
import { savePreset } from "@/stores/presets";
import { change, edit, focused, settle, useProject } from "@/stores/project";
import { attempt, toast } from "@/stores/toasts";
import { setLayout, useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Clip, Ease, Keyframe, Project, Ticks } from "@/types/project";

const COLORS = ["#ff5c5c", "#5b9dff", "#3fcf78", "#eab308", "#c084fc", "#fb923c", "#2dd4bf", "#f472b6"];
const [LEFT, PAD] = [46, 14];
const id = (path: string, t: Ticks) => `${path}@${t}`;
let copied: { path: string; keys: Keyframe[] }[] = [];

/** Graph of all values of a clip that change over time */
export function Curves() {
  const { project, seq, selection } = useProject((s) => s);
  const f = useMemo(() => focused(project, seq, selection), [project, seq, selection]);
  return (
    <section aria-label="Keyframe editor" className="flex h-full min-h-0 flex-col border-t bg-surface">
      {f && project && Object.keys(f.clip.keyframes ?? {}).length ? (
        <Editor key={f.clip.id} p={project} seq={seq} clip={f.clip} locked={f.track.locked} />
      ) : (
        <>
          <div className="flex h-8 shrink-0 items-center border-b px-3"><span className="flex-1 font-medium">Keyframes</span><IconButton label="Close the keyframe editor" onClick={() => setLayout({ showCurves: false })}><X /></IconButton></div>
          <p className="m-auto flex max-w-sm flex-col items-center gap-2 p-4 text-center text-muted"><Spline className="size-5 text-faint" aria-hidden />{f ? "This clip has no keyframes yet. Press the diamond beside a value in the inspector to start." : "Select a clip to see its keyframes."}</p>
        </>
      )}
    </section>
  );
}
function Editor({ p, seq, clip, locked }: { p: Project; seq: string; clip: Clip; locked: boolean }) {
  const chosen = useUi((s) => s.keys);
  const snapping = useUi((s) => s.snapping);
  const paths = useMemo(() => Object.keys(clip.keyframes ?? {}).sort(), [clip.keyframes]);
  const [path, setPath] = useState(paths[0]!);
  const now = paths.includes(path) ? path : paths[0]!;
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 600, h: 160 });
  const [frameBox, setFrameBox] = useState<{ x: number; y: number; w: number; h: number } | null>(null);
  const [hold, setHold] = useState<[number, number] | null>(null);
  const [easing, setEasing] = useState(false);
  useEffect(() => {
    const el = box.current!;
    const o = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    o.observe(el);
    return () => o.disconnect();
  }, []);
  const keys = keysAt(clip, now);
  const one = frame(p.settings.fps);
  // The range of the values stays while something is dragged, or the picture would move below the pointer.
  const [lo, hi] = hold ?? spread(keys);
  const x = (t: Ticks) => LEFT + (t / clip.duration) * (size.w - LEFT - PAD);
  const y = (v: number) => size.h - PAD - ((v - lo) / (hi - lo)) * (size.h - 2 * PAD);
  const time = (px: number) => ((px - LEFT) / (size.w - LEFT - PAD)) * clip.duration;
  const value = (py: number) => lo + ((size.h - PAD - py) / (size.h - 2 * PAD)) * (hi - lo);
  const picked = new Set(chosen);
  const mine = keys.filter((k) => picked.has(id(now, k.t)));
  const pick = (list: string[]) => useUi.setState({ keys: list });
  const snapTo = (t: Ticks, except: Ticks[]) => {
    const near = snapToFrame(p.settings.fps, clip.start + t) - clip.start;
    if (!snapping) return near;
    const reach = (7 / (size.w - LEFT - PAD)) * clip.duration;
    const spots = [usePlayer.getState().time - clip.start, 0, clip.duration, ...paths.flatMap((q) => keysAt(clip, q).map((k) => k.t)).filter((k) => !except.includes(k)), ...beatTimes(p, seq).map((b) => b - clip.start)];
    const best = spots.reduce((a, b) => (Math.abs(b - t) < Math.abs(a - t) ? b : a), Infinity);
    return Math.abs(best - t) < reach ? snapToFrame(p.settings.fps, clip.start + best) - clip.start : near;
  };
  /** Moves the chosen keyframes of this value. Two can never share a moment. */
  const drag = (k: Keyframe) => (e: React.PointerEvent) => {
    const me = id(now, k.t);
    const list = e.shiftKey ? (picked.has(me) ? chosen.filter((c) => c !== me) : [...chosen, me]) : picked.has(me) ? chosen : [me];
    pick(list);
    if (locked) return;
    const from = keysAt(clip, now);
    const moving = from.filter((q) => list.includes(id(now, q.t)));
    const rest = from.filter((q) => !moving.includes(q));
    setHold([lo, hi]);
    track(e, (dx, dy, m) => {
      const by = snapTo(clamp(k.t + (dx / (size.w - LEFT - PAD)) * clip.duration, 0, clip.duration), moving.map((q) => q.t)) - k.t;
      const up = m.altKey ? 0 : (-dy / (size.h - 2 * PAD)) * (hi - lo);
      const next = moving.map((q) => ({ ...q, t: clamp(q.t + by, 0, clip.duration), v: round(q.v + up, 4) }));
      if (new Set(next.map((q) => q.t)).size < next.length || rest.some((q) => next.some((n) => Math.abs(n.t - q.t) < one / 2))) return;
      change("Move keyframes", (c) => void (c.id === clip.id && (c.keyframes = { ...c.keyframes, [now]: [...rest, ...next].sort((a, b) => a.t - b.t) })), "curve keys");
      pick(next.map((q) => id(now, q.t)));
    }, () => (setHold(null), settle()));
  };
  const only = (label: string, g: (c: Clip) => void, merge?: string) => edit(label, (q, s) => ops.update(q, s, [clip.id], g), { merge });
  const nudge = (e: React.KeyboardEvent) => {
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
    if (!d || !mine.length || locked) return;
    e.preventDefault();
    e.stopPropagation();
    const next = mine.map((k) => ({ ...k, t: clamp(snapToFrame(p.settings.fps, clip.start + k.t + d[0]! * one * (e.shiftKey ? 10 : 1)) - clip.start, 0, clip.duration), v: round(k.v + (d[1]! * (hi - lo)) / (e.shiftKey ? 10 : 100), 4) }));
    const rest = keys.filter((k) => !mine.includes(k));
    if (rest.some((k) => next.some((n) => n.t === k.t)) || new Set(next.map((n) => n.t)).size < next.length) return;
    only("Move keyframes", (c) => void (c.keyframes = { ...c.keyframes, [now]: [...rest, ...next].sort((a, b) => a.t - b.t) }), "curve keys");
    pick(next.map((k) => id(now, k.t)));
  };
  const down = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    const r = box.current!.getBoundingClientRect();
    const [x0, y0] = [e.clientX - r.left, e.clientY - r.top];
    track(e, (dx, dy) => {
      const b = { x: Math.min(x0, x0 + dx), y: Math.min(y0, y0 + dy), w: Math.abs(dx), h: Math.abs(dy) };
      setFrameBox(b);
      pick(keys.filter((k) => x(k.t) >= b.x && x(k.t) <= b.x + b.w && y(k.v) >= b.y && y(k.v) <= b.y + b.h).map((k) => id(now, k.t)));
    }, (moved) => {
      setFrameBox(null);
      if (moved) return;
      pick([]);
      seek(clip.start + clamp(time(x0), 0, clip.duration));
    });
  };
  const all = () => paths.map((q) => ({ path: q, keys: keysAt(clip, q).filter((k) => picked.has(id(q, k.t))) })).filter((g) => g.keys.length);
  const copy = () => void (copied = structuredClone(all()));
  /** The first of the keyframes lands on the playhead. */
  const paste = (list: typeof copied, at: Ticks) => {
    if (!list.length) return;
    const first = Math.min(...list.flatMap((g) => g.keys.map((k) => k.t)));
    const out: string[] = [];
    only("Paste keyframes", (c) => {
      // One value can be pasted onto another one, for example from horizontal to vertical.
      const single = list.length === 1;
      for (const g of list) {
        const to = single ? now : g.path;
        if (!single && !c.keyframes?.[to] && !(to in c.transform) && to !== "blur") continue;
        for (const k of g.keys) {
          const t = snapToFrame(p.settings.fps, clip.start + at + k.t - first) - clip.start;
          if (t < 0 || t > c.duration) continue;
          putKey(c, to, t, k.v);
          c.keyframes![to] = c.keyframes![to]!.map((q) => (q.t === t ? { ...q, e: k.e } : q));
          out.push(id(to, t));
        }
      }
    });
    if (!out.length) toast("There is no room behind the playhead inside of the clip.", "warn");
    else pick(out);
  };
  const erase = () => {
    const list = all();
    only("Delete keyframes", (c) => list.forEach((g) => dropKeys(c, g.path, g.keys.map((k) => k.t))));
    pick([]);
  };
  const setEase = (e: Ease | undefined) => {
    const list = all();
    only("Easing", (c) => list.forEach((g) => { c.keyframes![g.path] = c.keyframes![g.path]!.map((k) => (g.keys.some((q) => q.t === k.t) ? { ...k, e: e ?? "linear" } : k)); }), "key ease");
  };
  const count = all().reduce((n, g) => n + g.keys.length, 0);
  const line = (q: string) => {
    const l = keysAt(clip, q);
    const [a, b] = q === now ? [lo, hi] : spread(l);
    const n = Math.max(60, Math.round(size.w / 4));
    return Array.from({ length: n + 1 }, (_, i) => {
      const t = (i / n) * clip.duration;
      return `${i ? "L" : "M"}${x(t).toFixed(1)} ${(size.h - PAD - ((keyframes(l, t)! - a) / (b - a)) * (size.h - 2 * PAD)).toFixed(1)}`;
    }).join("");
  };
  /** Handles of a custom curve between two keyframes */
  const handles = (i: number) => {
    const [a, b] = [keys[i]!, keys[i + 1]];
    if (!b || !Array.isArray(a.e) || !picked.has(id(now, a.t))) return null;
    const e = a.e;
    const [w, h] = [x(b.t) - x(a.t), y(b.v) - y(a.v)];
    return ([0, 2] as const).map((j) => {
      const [hx, hy] = [x(a.t) + e[j] * w, y(a.v) + e[j + 1]! * h];
      return (
        <g key={`${a.t}${j}`}>
          <path d={`M${j ? x(b.t) : x(a.t)} ${j ? y(b.v) : y(a.v)}L${hx} ${hy}`} stroke="var(--strong)" />
          <circle cx={hx} cy={hy} r={4} fill="var(--surface)" stroke="var(--foreground)" className="cursor-grab" onPointerDown={(ev) => {
            setHold([lo, hi]);
            track(ev, (dx, dy) => {
              const v = [...e] as [number, number, number, number];
              v[j] = round(clamp(e[j] + dx / w, 0, 1));
              if (Math.abs(h) > 1) v[j + 1] = round(clamp(e[j + 1]! + dy / h, -1, 2));
              only("Easing", (c) => void (c.keyframes![now] = c.keyframes![now]!.map((k) => (k.t === a.t ? { ...k, e: v } : k))), "handle");
            }, () => (setHold(null), settle()));
          }} />
        </g>
      );
    });
  };
  return (
    <>
      <div className="flex h-8 shrink-0 items-center gap-0.5 border-b pr-1 pl-3">
        <span className="font-medium">Keyframes</span>
        <span className="mr-auto truncate pl-2 text-muted">{clip.name}{count ? ` · ${count} selected` : ""}</span>
        <IconButton label="Copy the keyframes" disabled={!count} onClick={copy}><Copy /></IconButton>
        <IconButton label="Paste at the playhead" disabled={locked} onClick={() => (copied.length ? paste(copied, inside(clip, usePlayer.getState().time)) : toast("Copy keyframes first."))}><ClipboardPaste /></IconButton>
        <IconButton label="Duplicate at the playhead" disabled={!count || locked} onClick={() => paste(structuredClone(all()), inside(clip, usePlayer.getState().time))}><CopyPlus /></IconButton>
        <IconButton label="Delete the keyframes" disabled={!count || locked} onClick={erase}><Trash2 /></IconButton>
        <IconButton label="Save as an animation preset" onClick={() => void askText("Save the keyframes as a preset", clip.name).then((n) => n && attempt(async () => (await savePreset("animation", n, { animations: clip.animations, keyframes: Object.fromEntries(Object.entries(clip.keyframes!).filter(([q]) => !q.startsWith("fx.") && !q.startsWith("mask."))) }), toast("Saved the preset.", "ok"))))}><Save /></IconButton>
        <Button size="sm" aria-pressed={easing} disabled={!count || locked} onClick={() => setEasing(!easing)}>{count === 1 ? easeName(all()[0]!.keys[0]!.e) : "Easing"}</Button>
        <IconButton label="Close the keyframe editor" onClick={() => setLayout({ showCurves: false })}><X /></IconButton>
      </div>
      <div className="flex min-h-0 flex-1">
        <ul role="listbox" aria-label="Animated values" className="w-44 shrink-0 overflow-y-auto border-r py-1">
          {paths.map((q, i) => (
            <li key={q} role="option" aria-selected={q === now}>
              <button type="button" onClick={() => setPath(q)} className={cn("flex h-6 w-full items-center gap-2 px-2 text-left text-xs", q === now ? "bg-raised" : "text-muted hover:text-foreground")}>
                <span className="size-2 shrink-0 rounded-full" style={{ background: COLORS[i % COLORS.length] }} />
                <span className="truncate" title={pathName(clip, q)}>{pathName(clip, q)}</span>
                <span className="ml-auto text-faint tabular-nums">{keysAt(clip, q).length}</span>
              </button>
            </li>
          ))}
        </ul>
        <div ref={box} data-keys className="relative min-w-0 flex-1 overflow-hidden" onKeyDown={nudge}>
          <svg width={size.w} height={size.h} className="absolute inset-0 touch-none" onPointerDown={down} onDoubleClick={(e) => {
            if (locked || e.target !== e.currentTarget && (e.target as Element).tagName === "circle") return;
            const r = box.current!.getBoundingClientRect();
            const t = snapToFrame(p.settings.fps, clip.start + clamp(time(e.clientX - r.left), 0, clip.duration)) - clip.start;
            only("Add a keyframe", (c) => putKey(c, now, t, round(value(e.clientY - r.top), 4)));
            pick([id(now, t)]);
          }} aria-label={`Curve of ${pathName(clip, now)}`}>
            {[0, 0.25, 0.5, 0.75, 1].map((s) => {
              const v = lo + s * (hi - lo);
              return <g key={s}><path d={`M${LEFT} ${y(v)}H${size.w - PAD}`} stroke="var(--border)" /><text x={LEFT - 5} y={y(v) + 3} fontSize={9} textAnchor="end" fill="var(--faint)">{round(v, hi - lo > 20 ? 0 : 2)}</text></g>;
            })}
            <path d={`M${x(0)} 0V${size.h}M${x(clip.duration)} 0V${size.h}`} stroke="var(--strong)" />
            {paths.map((q, i) => q !== now && <path key={q} d={line(q)} fill="none" stroke={COLORS[i % COLORS.length]} opacity={0.25} />)}
            <path d={line(now)} fill="none" stroke={COLORS[paths.indexOf(now) % COLORS.length]} strokeWidth={2} />
            {keys.map((_, i) => handles(i))}
            {keys.map((k) => {
              const on = picked.has(id(now, k.t));
              return <circle key={k.t} cx={x(k.t)} cy={y(k.v)} r={on ? 6 : 5} fill={on ? "var(--accent)" : "var(--foreground)"} stroke="var(--surface)" strokeWidth={1.5} className="cursor-move" tabIndex={0} role="slider" aria-label={`${pathName(clip, now)} at ${seconds(k.t).toFixed(2)} s`} aria-valuenow={round(k.v)} onFocus={() => !on && pick([id(now, k.t)])} onPointerDown={drag(k)} />;
            })}
            {frameBox && <rect x={frameBox.x} y={frameBox.y} width={frameBox.w} height={frameBox.h} fill="rgb(239 47 47 / 0.12)" stroke="var(--accent)" />}
          </svg>
          <Head clip={clip} x={x} />
        </div>
        {easing && count > 0 && <div className="w-64 shrink-0 overflow-y-auto border-l p-2"><p className="mb-1.5 text-xs text-faint">The way to the next keyframe</p><EasePicker value={all()[0]!.keys[0]!.e} onChange={setEase} /></div>}
      </div>
      <p className="shrink-0 border-t px-3 py-1 text-xs text-faint"><Tip text="Shift adds to the selection. Alt keeps the value while you move in time."><span>Double-click adds a keyframe. Drag to move, or draw a frame to select several.</span></Tip></p>
    </>
  );
}
function Head({ clip, x }: { clip: Clip; x: (t: Ticks) => number }) {
  const time = usePlayer((s) => s.time);
  if (time < clip.start || time > ops.end(clip)) return null;
  return <div className="pointer-events-none absolute inset-y-0 w-px bg-accent" style={{ left: x(time - clip.start) }} />;
}
function spread(k: Keyframe[]): [number, number] {
  const v = k.map((q) => q.v);
  const [a, b] = [Math.min(...v), Math.max(...v)];
  const room = (b - a || Math.max(0.5, Math.abs(a) * 0.5)) * (b === a ? 1 : 0.25);
  return [a - room, b + room];
}
