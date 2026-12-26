import { ChevronRight, Diamond, Flag, Group, Magnet, Maximize2, MousePointer2, Plus, Scissors, SlidersVertical, SplitSquareHorizontal, Trash2, UnfoldHorizontal, ZoomIn, ZoomOut } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button, ContextMenu, IconButton, Menu } from "@/components/ui";
import { ClipView, type Grip } from "@/features/timeline/ClipView";
import { toTime } from "@/features/timeline/draw";
import { Head } from "@/features/timeline/Heads";
import { addTrackItems, clipMenu, laneMenu } from "@/features/timeline/menus";
import { Ruler } from "@/features/timeline/Ruler";
import { addMarker, command, fitTimeline, hint, remove, split } from "@/lib/commands";
import { type Dragged, track as follow, useDrag, zone } from "@/lib/drag";
import { fillPlace, insert, needsClip } from "@/lib/insert";
import { timecode } from "@/lib/time";
import { beatTimes } from "@/lib/tools";
import { clamp, cn, plural } from "@/lib/utils";
import { pause, seek, usePlayer } from "@/stores/player";
import { edit, enter, leave, pick, select, settle, useProject } from "@/stores/project";
import { report } from "@/stores/toasts";
import { setLayout, toPx, useUi, zoomTo, type Tool } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Project, Sequence, Ticks } from "@/types/project";

const HEAD = 204;
/** The visible range moves in steps of this many pixels, so that scrolling does not redraw every clip. */
const STEP = 600;
/** Room behind the last clip */
const TAIL = 600;

const heightOf = (h: number) => clamp(h, 24, 240);

export function Timeline() {
  const project = useProject((s) => s.project)!;
  const seq = useProject((s) => s.seq);
  const s = useMemo(() => ops.sequence(project, seq), [project, seq]);
  return (
    <section aria-label="Timeline" className="flex h-full min-h-0 flex-col bg-background">
      <Bar p={project} s={s} />
      <Lanes p={project} s={s} />
    </section>
  );
}

const TOOLS: { id: Tool; command: string; icon: React.ReactNode }[] = [
  { id: "select", command: "toolSelect", icon: <MousePointer2 /> },
  { id: "cut", command: "toolCut", icon: <Scissors /> },
  { id: "slip", command: "toolSlip", icon: <UnfoldHorizontal /> },
  { id: "slide", command: "toolSlide", icon: <Group /> },
];
function Bar({ p, s }: { p: Project; s: Sequence }) {
  const { tool, snapping, zoom, showMixer, showCurves } = useUi((x) => x);
  const trail = useProject((x) => x.trail);
  const some = useProject((x) => x.selection.length > 0);
  const name = (id: string) => p.sequences.find((q) => q.id === id)?.name ?? "";
  return (
    <div className="flex h-9 shrink-0 items-center gap-0.5 overflow-hidden border-b bg-surface px-2">
      <div role="group" aria-label="Tools" className="flex gap-0.5">
        {TOOLS.map((t) => (
          <IconButton key={t.id} label={hint(t.command)} aria-pressed={tool === t.id} onClick={() => useUi.setState({ tool: t.id })}>
            {t.icon}
          </IconButton>
        ))}
      </div>
      <i className="mx-1 h-4 w-px bg-border" />
      <IconButton label={hint("split")} onClick={split}><SplitSquareHorizontal /></IconButton>
      <IconButton label={hint("delete")} disabled={!some} onClick={() => remove(false)}><Trash2 /></IconButton>
      <IconButton label={hint("marker")} onClick={addMarker}><Flag /></IconButton>
      <IconButton label={hint("snapping")} aria-pressed={snapping} onClick={command("snapping").run}><Magnet /></IconButton>
      <Menu align="start" trigger={<Button variant="ghost" size="sm"><Plus />Track</Button>} items={addTrackItems()} />
      {trail.length > 0 && (
        <nav aria-label="Open sequences" className="ml-2 flex min-w-0 items-center gap-0.5 text-xs">
          {trail.map((id) => (
            <span key={id} className="flex items-center">
              <button type="button" className="truncate rounded px-1 text-muted hover:text-foreground" onClick={() => leave(id)}>{name(id)}</button>
              <ChevronRight className="size-3 text-faint" aria-hidden />
            </span>
          ))}
          <span className="truncate px-1 font-medium">{s.name}</span>
        </nav>
      )}
      <span className="ml-auto pr-2 text-xs whitespace-nowrap text-faint tabular-nums">
        {timecode(p.settings.fps, ops.lengthOf(s))} · {plural(s.tracks.reduce((n, t) => n + t.clips.length, 0), "clip")}
      </span>
      <IconButton label={hint("panelCurves")} aria-pressed={showCurves} onClick={() => setLayout({ showCurves: !showCurves })}><Diamond /></IconButton>
      <IconButton label={hint("panelMixer")} aria-pressed={showMixer} onClick={() => setLayout({ showMixer: !showMixer })}><SlidersVertical /></IconButton>
      <i className="mx-1 h-4 w-px bg-border" />
      <IconButton label={hint("zoomOut")} onClick={command("zoomOut").run}><ZoomOut /></IconButton>
      <input type="range" aria-label="Scale of the timeline" min={-1} max={11} step={0.05} value={Math.log2(zoom)} onChange={(e) => zoomTo(2 ** Number(e.target.value), Math.max(0, toPx(usePlayer.getState().time, zoom) - useUi.getState().scroll))} className="w-24" />
      <IconButton label={hint("zoomIn")} onClick={command("zoomIn").run}><ZoomIn /></IconButton>
      <IconButton label={hint("zoomFit")} onClick={fitTimeline}><Maximize2 /></IconButton>
    </div>
  );
}

function Lanes({ p, s }: { p: Project; s: Sequence }) {
  const { zoom, scroll, tool } = useUi((x) => x);
  const selection = useProject((x) => x.selection);
  const missing = useProject((x) => x.missing);
  const lanes = useRef<HTMLDivElement>(null);
  const bar = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  const [line, setLine] = useState<Ticks | null>(null);
  const [box, setBox] = useState<{ x: number; y: number; w: number; h: number } | null>(null);
  const [ghost, setGhost] = useState<{ time: Ticks; track?: string; clip?: string; length: Ticks; insert: boolean } | null>(null);
  const media = useMemo(() => new Map(p.media.map((m) => [m.id, m])), [p.media]);
  const chosen = useMemo(() => new Set(selection), [selection]);
  const lost = useMemo(() => new Set(missing), [missing]);
  const length = ops.lengthOf(s);
  const total = Math.max(width, toPx(length, zoom) + TAIL);

  useEffect(() => {
    const el = lanes.current;
    if (!el) return;
    const o = new ResizeObserver(() => setWidth(el.clientWidth));
    o.observe(el);
    setWidth(el.clientWidth);
    return () => o.disconnect();
  }, []);
  // The scroll bar below and the position in the store follow each other.
  useEffect(() => {
    if (bar.current && Math.abs(bar.current.scrollLeft - scroll) > 1) bar.current.scrollLeft = scroll;
  }, [scroll, total]);
  useEffect(() => {
    const el = lanes.current;
    if (!el) return;
    const wheel = (e: WheelEvent) => {
      const u = useUi.getState();
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        zoomTo(u.zoom * Math.exp(-e.deltaY * (e.ctrlKey && !e.metaKey ? 0.012 : 0.004)), e.clientX - el.getBoundingClientRect().left);
      } else if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
        e.preventDefault();
        useUi.setState({ scroll: Math.max(0, u.scroll + (e.deltaX || e.deltaY)) });
      }
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  }, []);

  const timeAt = useCallback((x: number) => toTime(x - lanes.current!.getBoundingClientRect().left + useUi.getState().scroll, useUi.getState().zoom), []);
  /** Index in the document, where the lowest track is the first */
  const laneAt = useCallback((y: number): number => {
    const rows = [...(lanes.current?.querySelectorAll<HTMLElement>("[data-lane]") ?? [])];
    const i = rows.findIndex((r) => y < r.getBoundingClientRect().bottom);
    return rows.length - 1 - (i < 0 ? rows.length - 1 : i);
  }, []);
  const snap = useCallback((edges: Ticks[], points: Ticks[], off: boolean): Ticks => {
    const u = useUi.getState();
    if (!u.snapping || off) {
      setLine(null);
      return 0;
    }
    const r = ops.snapBy(edges, points, toTime(8, u.zoom));
    setLine(r.at ?? null);
    return r.by;
  }, []);

  const grab = useCallback((e: React.PointerEvent, id: string, grip: Grip) => {
    if (e.button === 2 && !useProject.getState().selection.includes(id)) pick(id);
    if (e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).focus?.({ preventScroll: true });
    const state = useProject.getState();
    const base = state.project!;
    const sq = state.seq;
    const now = ops.sequence(base, sq);
    const f = ops.findClip(now, id);
    if (!f) return;
    const { tool: active, zoom: z } = useUi.getState();
    if (active === "cut" && grip === "move") {
      const t = timeAt(e.clientX);
      const by = useUi.getState().snapping && !e.altKey ? ops.snapBy([t], [usePlayer.getState().time], toTime(8, z)).by : 0;
      return void edit("Split", (q) => ops.split(q, sq, [id], t + by));
    }
    const was = state.selection.includes(id);
    if (e.shiftKey || e.metaKey || e.ctrlKey) {
      if (grip === "move") return pick(id, { add: true });
    } else if (!was) pick(id, { alone: e.altKey });
    if (grip === "transition") return useUi.setState({ tab: "animate" });
    if (f.track.locked) return;
    const key = `${grip}${e.timeStamp}`;
    const moving = new Set(useProject.getState().selection);
    if (grip !== "move") ops.partners(now, [id]).forEach((x) => moving.add(x));
    const points = ops.snapPoints(base, sq, moving, [usePlayer.getState().time, ...beatTimes(base, sq)]);
    const y0 = laneAt(e.clientY);
    const clips = ops.clipsOf(now, moving);
    const apply = (label: string, q: Project) => {
      // Each step starts from the document at the beginning of the drag, so that nothing adds up.
      edit(label, () => q, { merge: key });
    };
    follow(
      e,
      (dx, _dy, m) => {
        const d = toTime(dx, z);
        if (grip === "fadeIn" || grip === "fadeOut") {
          const c = f.clip;
          return apply("Fade", ops.update(base, sq, [id], (x) => void (x.audio[grip] = Math.round(clamp(c.audio[grip] + (grip === "fadeIn" ? d : -d), 0, c.duration)))));
        }
        if (grip === "start" || grip === "end") {
          const edge = grip === "start" ? f.clip.start : ops.end(f.clip);
          return apply("Trim", ops.trim(base, sq, id, grip, d + snap([edge + d], points, m.altKey), m.shiftKey));
        }
        if (active === "slip") return apply("Slip", ops.slip(base, sq, id, -d * f.clip.speed));
        if (active === "slide") return apply("Slide", ops.slide(base, sq, id, d + snap([f.clip.start + d, ops.end(f.clip) + d], points, m.altKey)));
        const by = d + snap(clips.flatMap((c) => [c.start + d, ops.end(c) + d]), points, m.altKey);
        apply("Move", ops.move(base, sq, moving, by, laneAt(m.clientY) - y0));
      },
      (moved) => {
        setLine(null);
        settle();
        if (!moved && was && !e.shiftKey && !e.metaKey && !e.ctrlKey && grip === "move") pick(id, { alone: e.altKey });
        // A second click on a compound clip opens it.
        if (!moved && e.detail === 2 && f.clip.kind === "sequence") enter(f.clip.sequence!);
        if (!moved && e.detail === 2 && f.clip.text) useUi.setState({ tab: "text" });
      },
    );
  }, [laneAt, snap, timeAt]);
  const press = useCallback((e: React.KeyboardEvent, id: string) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    e.stopPropagation();
    pick(id, { add: e.shiftKey });
  }, []);

  /** Pressing free space moves the playhead. Dragging draws a frame around clips. */
  const empty = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    const el = lanes.current!;
    const r = el.getBoundingClientRect();
    const keep = e.shiftKey || e.metaKey || e.ctrlKey ? useProject.getState().selection : [];
    const [x0, y0] = [e.clientX - r.left, e.clientY - r.top];
    const at = timeAt(e.clientX);
    follow(
      e,
      (dx, dy) => {
        const b = { x: Math.min(x0, x0 + dx), y: Math.min(y0, y0 + dy), w: Math.abs(dx), h: Math.abs(dy) };
        setBox(b);
        const { scroll: sx, zoom: z } = useUi.getState();
        const [a, z1] = [toTime(b.x + sx, z), toTime(b.x + b.w + sx, z)];
        const hit: string[] = [];
        for (const row of el.querySelectorAll<HTMLElement>("[data-lane]")) {
          const q = row.getBoundingClientRect();
          if (q.bottom - r.top < b.y || q.top - r.top > b.y + b.h) continue;
          const t = s.tracks.find((k) => k.id === row.dataset.lane);
          for (const c of t?.clips ?? []) if (c.start < z1 && ops.end(c) > a) hit.push(c.id);
        }
        select([...new Set([...keep, ...hit])]);
      },
      (moved) => {
        setBox(null);
        if (moved) return;
        if (!keep.length) select([]);
        pause();
        seek(at);
      },
    );
  };

  // Things dropped from the library
  useEffect(() => {
    const place = (d: Dragged, x: number, y: number) => {
      const { p: q, s: now } = { p: useProject.getState().project!, s: ops.sequence(useProject.getState().project!, useProject.getState().seq) };
      const t = now.tracks[laneAt(y)];
      const raw = Math.max(0, timeAt(x));
      if (needsClip(d)) {
        const c = t?.clips.find((k) => k.start <= raw && ops.end(k) > raw);
        return c && !t!.locked && t!.kind !== "audio" ? { time: c.start, track: t!.id, clip: c.id, length: c.duration } : null;
      }
      // A file dropped onto an empty place of a template fills it.
      const under = t && !t.locked && (d.kind === "asset" || (d.kind === "media" && d.ids.length === 1)) ? t.clips.find((k) => k.start <= raw && ops.end(k) > raw && ops.mediaOf(q, k)?.placeholder) : undefined;
      if (under) return { time: under.start, track: t!.id, clip: under.id, length: under.duration, fill: true };
      const m = d.kind === "media" ? q.media.filter((k) => d.ids.includes(k.id)) : [];
      const len = m.reduce((n, k) => n + ops.clipFromMedia(q, k).duration, 0) || 4 * 705_600_000;
      const by = useUi.getState().snapping ? ops.snapBy([raw, raw + len], ops.snapPoints(q, now.id, new Set(), [usePlayer.getState().time]), toTime(8, useUi.getState().zoom)).by : 0;
      return { time: Math.max(0, raw + by), track: t?.id, length: len };
    };
    return zone(lanes.current, {
      over: (d, x, y) => {
        const g = place(d, x, y);
        setGhost(g && { ...g, insert: false });
        return !!g;
      },
      drop: (d, x, y) => {
        const g = place(d, x, y);
        setGhost(null);
        if (g?.clip && "fill" in g) fillPlace(d, g.clip).catch(report);
        else if (g) insert(d, g).catch(report);
      },
      leave: () => setGhost(null),
    });
  }, [laneAt, timeAt]);

  const from = Math.floor(scroll / STEP) * STEP - STEP;
  const to = from + Math.ceil(width / STEP) * STEP + 3 * STEP;
  const rows = [...s.tracks].reverse();
  const firstId = selection[0] ?? rows.flatMap((t) => t.clips)[0]?.id;
  const dragging = useDrag((d) => d.what !== null);
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0">
        <div className="shrink-0 border-r border-b bg-surface" style={{ width: HEAD }} />
        <div className="min-w-0 flex-1"><Ruler p={p} s={s} width={width} /></div>
      </div>
      <div className="relative flex min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
        <div className="shrink-0 border-r bg-surface" style={{ width: HEAD }}>
          {rows.map((t, i) => <Head key={t.id} t={t} index={rows.length - 1 - i} count={rows.length} height={heightOf(t.height)} />)}
        </div>
        <div ref={lanes} data-lanes className={cn("relative min-h-full min-w-0 flex-1 self-stretch overflow-hidden", tool === "cut" && "cursor-crosshair")} onPointerDown={empty}>
          <div className="absolute inset-0" style={{ transform: `translateX(${-scroll}px)`, width: total }}>
            {rows.map((t) => (
              <Lane key={t.id} height={heightOf(t.height)} off={t.hidden || t.locked} menu={(x) => { const c = t.clips.find((k) => k.start <= timeAt(x) && ops.end(k) > timeAt(x)); return c ? clipMenu(c) : laneMenu(t, timeAt(x)); }} id={t.id}>
                {t.clips.map((c) => {
                  const x = toPx(c.start, zoom);
                  if (x > to || x + toPx(c.duration, zoom) < from) return null;
                  const m = c.media ? media.get(c.media) : undefined;
                  return <ClipView key={c.id} clip={c} track={t} media={m} zoom={zoom} height={heightOf(t.height)} from={from} to={to} selected={chosen.has(c.id)} missing={!!m && lost.has(m.id)} first={c.id === firstId} grab={grab} press={press} />;
                })}
                {ghost && ghost.track === t.id && <div className={cn("pointer-events-none absolute inset-y-px z-30 rounded-[4px] border-2 border-accent bg-accent/20")} style={{ left: toPx(ghost.time, zoom), width: Math.max(6, toPx(ghost.length, zoom)) }} />}
              </Lane>
            ))}
            {s.inPoint !== undefined && s.outPoint !== undefined && <div className="pointer-events-none absolute inset-y-0 border-x border-warn/60 bg-warn/5" style={{ left: toPx(s.inPoint, zoom), width: toPx(s.outPoint - s.inPoint, zoom) }} />}
            {line !== null && <div className="pointer-events-none absolute inset-y-0 z-30 w-px bg-warn" style={{ left: toPx(line, zoom) }} />}
          </div>
          {length === 0 && !dragging && <p className="pointer-events-none absolute inset-x-0 top-5 text-center text-muted">Drag media from the library to this place, or press Enter on it.</p>}
          {box && <div className="pointer-events-none absolute z-30 border border-accent bg-accent/15" style={{ left: box.x, top: box.y, width: box.w, height: box.h }} />}
          <Playhead p={p} width={width} />
        </div>
      </div>
      <div className="flex shrink-0">
        <div className="shrink-0 border-r bg-surface" style={{ width: HEAD }} />
        <div ref={bar} className="h-3 min-w-0 flex-1 overflow-x-auto overflow-y-hidden" onScroll={(e) => { const x = e.currentTarget.scrollLeft; if (Math.abs(x - useUi.getState().scroll) > 1) useUi.setState({ scroll: x }); }}>
          <div style={{ width: total, height: 1 }} />
        </div>
      </div>
    </div>
  );
}

function Lane({ id, height, off, menu, children }: { id: string; height: number; off: boolean; menu: (x: number) => ReturnType<typeof clipMenu>; children: React.ReactNode }) {
  const x = useRef(0);
  return (
    <ContextMenu items={() => menu(x.current)}>
      <div data-lane={id} className={cn("relative border-b", off && "bg-[repeating-linear-gradient(135deg,transparent_0_6px,var(--raised)_6px_7px)]")} style={{ height }} onContextMenu={(e) => (x.current = e.clientX)}>
        {children}
      </div>
    </ContextMenu>
  );
}

function Playhead({ p, width }: { p: Project; width: number }) {
  const time = usePlayer((x) => x.time);
  const playing = usePlayer((x) => x.playing);
  const { zoom, scroll } = useUi((x) => x);
  const x = toPx(time, zoom) - scroll;
  useEffect(() => {
    // While playing, the view turns pages instead of moving all the time.
    if (playing && (x > width - 40 || x < 0)) useUi.setState({ scroll: Math.max(0, toPx(time, zoom) - 80) });
  }, [playing, x, width, time, zoom]);
  if (x < -10 || x > width + 10) return null;
  return (
    <div className="pointer-events-none absolute inset-y-0 z-40 w-px bg-accent" style={{ transform: `translateX(${x}px)` }}>
      <div className="absolute top-0 -left-1 size-0 border-x-5 border-t-6 border-x-transparent border-t-accent" />
      <span className="sr-only">Playhead at {timecode(p.settings.fps, time)}</span>
    </div>
  );
}
