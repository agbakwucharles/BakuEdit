import { ChevronDown, ChevronLeft, ChevronRight, Diamond, RotateCcw } from "lucide-react";
import { createContext, useContext, useId, useRef, useState, type ReactNode } from "react";
import { Button, IconButton, Input } from "@/components/ui";
import { ease } from "@/animations/evaluate";
import { EASES } from "@/animations/presets";
import { track } from "@/lib/drag";
import { dropKeys, fixed, keysAt, pathName, read, toggleKey, write } from "@/lib/props";
import { cn, clamp, round } from "@/lib/utils";
import { seek, usePlayer } from "@/stores/player";
import { change, settle } from "@/stores/project";
import type { Clip, Ease, Media, Project, Ticks, Track } from "@/types/project";

export interface Focus { clip: Clip; track: Track; media?: Media; project: Project; many: number }
export const FocusContext = createContext<Focus | null>(null);
export const useFocus = (): Focus => {
  const f = useContext(FocusContext);
  if (!f) throw new Error("no clip");
  return f;
};
/** The playhead inside of a clip, counted from its start */
export const inside = (c: Clip, t: Ticks): Ticks => clamp(t - c.start, 0, c.duration);
/** Renders with the playhead only where that matters. */
export const useClipTime = (c: Clip, on: boolean) => usePlayer((s) => (on ? inside(c, s.time) : 0));

export function Group({ title, children, action, open: initial = true }: { title: string; children: ReactNode; action?: ReactNode; open?: boolean }) {
  const [open, setOpen] = useState(initial);
  const id = useId();
  return (
    <section className="border-b" aria-labelledby={id}>
      <div className="flex h-8 items-center pr-2">
        <button id={id} type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex h-full flex-1 items-center gap-1 pl-2 text-left font-medium">
          <ChevronDown className={cn("size-3.5 text-faint transition-transform", !open && "-rotate-90")} aria-hidden />
          {title}
        </button>
        {action}
      </div>
      {open && <div className="flex flex-col gap-1.5 px-3 pb-3">{children}</div>}
    </section>
  );
}
export const Line = ({ label, children }: { label: string; children: ReactNode }) => (
  <div className="flex min-h-7 items-center gap-2">
    <span className="w-24 shrink-0 truncate text-muted" title={label}>{label}</span>
    <div className="flex min-w-0 flex-1 items-center gap-1.5">{children}</div>
  </div>
);

export interface Scale { min: number; max: number; step?: number; /** Shown value = stored value × `by` */ by?: number; unit?: string; digits?: number; neutral?: number; /** Typed values may pass the ends of the slider. */ hard?: [number, number] }
/** Number box: type a value, or drag it sideways */
export function Num({ value, onChange, onDone, label, min, max, step = 1, digits = 0, unit, className }: { value: number; onChange: (v: number) => void; onDone?: () => void; label: string; min: number; max: number; step?: number; digits?: number; unit?: string; className?: string }) {
  const [text, setText] = useState<string | null>(null);
  const shown = text ?? `${round(value, digits)}`;
  const put = (s: string) => {
    const v = Number(s.replace(",", ".").replace(/[^\d.\-e]/g, ""));
    if (s.trim() && Number.isFinite(v)) onChange(clamp(v, min, max));
    onDone?.();
    setText(null);
  };
  return (
    <span className={cn("relative w-16 shrink-0", className)}>
      <Input
        role="spinbutton"
        aria-label={label}
        aria-valuenow={round(value, digits)}
        aria-valuemin={min}
        aria-valuemax={max}
        className={cn("h-6 px-1.5 text-right tabular-nums", text === null && "cursor-ew-resize", unit && "pr-5")}
        value={shown}
        onChange={(e) => setText(e.target.value)}
        onBlur={(e) => text !== null && put(e.target.value)}
        onPointerDown={(e) => {
          if (document.activeElement === e.currentTarget) return;
          const el = e.currentTarget;
          const from = value;
          track(e, (dx, _dy, m) => onChange(clamp(round(from + Math.round(dx / 2) * step * (m.shiftKey ? 10 : 1), 6), min, max)), (moved) => {
            onDone?.();
            if (!moved) {
              el.focus();
              el.select();
            }
          });
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") put(e.currentTarget.value);
          else if (e.key === "Escape") setText(null);
          else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
            e.preventDefault();
            onChange(clamp(round(value + (e.key === "ArrowUp" ? 1 : -1) * step * (e.shiftKey ? 10 : 1), 6), min, max));
          }
        }}
      />
      {unit && <span className="pointer-events-none absolute inset-y-0 right-1.5 flex items-center text-[10px] text-faint">{unit}</span>}
    </span>
  );
}
export function Range({ value, onChange, onDone, label, min, max, step, neutral }: { value: number; onChange: (v: number) => void; onDone?: () => void; label: string; min: number; max: number; step: number; neutral?: number }) {
  return <input type="range" aria-label={label} className="h-4 min-w-0 flex-1 accent-accent-solid" min={min} max={max} step={step} value={clamp(value, min, max)} onChange={(e) => onChange(Number(e.target.value))} onPointerUp={onDone} onKeyUp={onDone} onDoubleClick={() => neutral !== undefined && (onChange(neutral), onDone?.())} title={neutral === undefined ? undefined : "Double-click to reset"} />;
}
/** A fixed value without keyframes */
export function Plain({ label, value, onChange, scale }: { label: string; value: number; onChange: (v: number) => void; scale: Scale }) {
  const { min, max, by = 1, unit, digits = 0, neutral, hard } = scale;
  const step = scale.step ?? (max - min) / 200;
  return (
    <Line label={label}>
      <Range label={label} min={min} max={max} step={step} value={value} neutral={neutral} onChange={onChange} onDone={settle} />
      <Num label={label} value={value * by} min={(hard?.[0] ?? min) * by} max={(hard?.[1] ?? max) * by} step={Math.max(step * by, 10 ** -digits)} digits={digits} unit={unit} onChange={(v) => onChange(v / by)} onDone={settle} />
    </Line>
  );
}
/** A value of the clip that can have keyframes */
export function Value({ path, label, scale }: { path: string; label?: string; scale: Scale }) {
  const { clip } = useFocus();
  const keys = keysAt(clip, path);
  const t = useClipTime(clip, keys.length > 0);
  const value = keys.length ? read(clip, path, t) : fixed(clip, path);
  const name = label ?? pathName(clip, path);
  const { min, max, by = 1, unit, digits = 0, neutral, hard } = scale;
  const step = scale.step ?? (max - min) / 200;
  const set = (v: number) => change(name, (c) => write(c, path, v, inside(c, usePlayer.getState().time)), `value ${path}`);
  const on = keys.some((k) => k.t === t);
  const prev = keys.filter((k) => k.t < t).pop();
  const next = keys.find((k) => k.t > t);
  return (
    <div className="flex min-h-7 items-center gap-1.5" data-path={path}>
      <span className="w-22 shrink-0 truncate text-muted" title={name}>{name}</span>
      <Range label={name} min={min} max={max} step={step} value={value} neutral={neutral} onChange={set} onDone={settle} />
      <Num label={name} value={value * by} min={(hard?.[0] ?? min) * by} max={(hard?.[1] ?? max) * by} step={Math.max(step * by, 10 ** -digits)} digits={digits} unit={unit} onChange={(v) => set(v / by)} onDone={settle} className="w-15" />
      <span className="flex shrink-0 items-center">
        {keys.length > 0 && <Button variant="ghost" size="tiny" className="w-3" aria-label={`Previous keyframe of ${name}`} disabled={!prev} onClick={() => prev && seek(clip.start + prev.t)}><ChevronLeft /></Button>}
        <IconButton label={on ? "Remove the keyframe" : keys.length ? "Add a keyframe here" : "Animate with keyframes"} size="tiny" aria-pressed={on} className={cn(keys.length > 0 && "text-warn aria-pressed:text-warn")} onClick={() => change("Keyframe", (c) => toggleKey(c, path, inside(c, usePlayer.getState().time)))}>
          <Diamond fill={on ? "currentColor" : "none"} />
        </IconButton>
        {keys.length > 0 && <Button variant="ghost" size="tiny" className="w-3" aria-label={`Next keyframe of ${name}`} disabled={!next} onClick={() => next && seek(clip.start + next.t)}><ChevronRight /></Button>}
      </span>
    </div>
  );
}
export const Reset = ({ label, paths, run }: { label: string; paths: string[]; run: (c: Clip) => void }) => (
  <IconButton label={label} size="tiny" onClick={() => change(label, (c) => (paths.forEach((p) => dropKeys(c, p)), run(c)))}><RotateCcw /></IconButton>
);

/** Colors are #rrggbb or #rrggbbaa. */
export function Color({ value, onChange, label, clear }: { value: string | null | undefined; onChange: (v: string | undefined) => void; label: string; clear?: boolean }) {
  const [text, setText] = useState<string | null>(null);
  const solid = (value ?? "#ffffff").slice(0, 7);
  const alpha = value && value.length === 9 ? parseInt(value.slice(7), 16) / 255 : 1;
  const join = (c: string, a: number) => (a >= 1 ? c : c + Math.round(a * 255).toString(16).padStart(2, "0"));
  if (clear && !value) return <Button size="sm" onClick={() => onChange("#000000")}>Add</Button>;
  return (
    <>
      <span className="checker relative size-6 shrink-0 overflow-hidden rounded border">
        <span className="absolute inset-0" style={{ background: value ?? undefined }} />
        <input type="color" aria-label={label} className="absolute -inset-2 size-12 cursor-pointer opacity-0" value={solid} onChange={(e) => onChange(join(e.target.value, alpha))} onBlur={settle} />
      </span>
      <Input aria-label={`${label} as text`} className="h-6 min-w-0 flex-1 px-1.5 font-mono text-xs" value={text ?? value ?? ""} onChange={(e) => {
        setText(e.target.value);
        if (/^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(e.target.value)) onChange(e.target.value.toLowerCase());
      }} onBlur={() => (setText(null), settle())} />
      <Num label={`Opacity of ${label}`} value={alpha * 100} min={0} max={100} unit="%" className="w-14" onChange={(v) => onChange(join(solid, v / 100))} onDone={settle} />
      {clear && <Button variant="ghost" size="tiny" aria-label={`Remove ${label}`} onClick={() => onChange(undefined)}>×</Button>}
    </>
  );
}

// Easing

const CURVES: { name: string; v: [number, number, number, number] }[] = [
  { name: "Soft", v: [0.25, 0.1, 0.25, 1] }, { name: "Snappy", v: [0.16, 1, 0.3, 1] }, { name: "Late", v: [0.7, 0, 0.84, 0] }, { name: "Overshoot", v: [0.34, 1.56, 0.64, 1] }, { name: "Wind-up", v: [0.36, 0, 0.66, -0.56] }, { name: "Sharp", v: [0.87, 0, 0.13, 1] },
];
export const easePath = (e: Ease, w: number, h: number, pad = 0) => Array.from({ length: 41 }, (_, i) => `${i ? "L" : "M"}${(pad + (i / 40) * (w - 2 * pad)).toFixed(1)} ${(h - pad - ease(e, i / 40) * (h - 2 * pad)).toFixed(1)}`).join("");
/** Named curves, and one with handles that can be dragged */
export function EasePicker({ value, onChange, auto }: { value: Ease | undefined; onChange: (e: Ease | undefined) => void; auto?: string }) {
  const svg = useRef<SVGSVGElement>(null);
  const custom = Array.isArray(value) ? value : undefined;
  const [w, h, m] = [220, 150, 35];
  const at = (x: number, y: number) => [m + x * (w - 2 * m), h - m - y * (h - 2 * m)] as const;
  const drag = (i: 0 | 2) => (e: React.PointerEvent) => {
    if (!custom) return;
    const from = [...custom] as [number, number, number, number];
    const k = w / svg.current!.getBoundingClientRect().width;
    track(e, (dx, dy) => {
      const v = [...from] as typeof from;
      v[i] = round(clamp(from[i] + (dx * k) / (w - 2 * m), 0, 1), 3);
      v[i + 1] = round(clamp(from[i + 1]! - (dy * k) / (h - 2 * m), -1, 2), 3);
      onChange(v);
    }, settle);
  };
  const nudge = (i: 0 | 2) => (e: React.KeyboardEvent) => {
    const d = { ArrowLeft: [-0.05, 0], ArrowRight: [0.05, 0], ArrowUp: [0, 0.05], ArrowDown: [0, -0.05] }[e.key];
    if (!d || !custom) return;
    e.preventDefault();
    const v = [...custom] as typeof custom;
    v[i] = round(clamp(v[i] + d[0]!, 0, 1), 3);
    v[i + 1] = round(clamp(v[i + 1]! + d[1]!, -1, 2), 3);
    onChange(v);
  };
  return (
    <div className="flex flex-col gap-1.5">
      <div role="radiogroup" aria-label="Easing" className="grid grid-cols-4 gap-1">
        {[...(auto ? [{ id: "", name: auto }] : []), ...EASES].map((e) => {
          const on = e.id === "" ? value === undefined : value === e.id;
          return (
            <button key={e.id} type="button" role="radio" aria-checked={on} onClick={() => onChange(e.id || undefined)} className={cn("flex flex-col items-center rounded border py-1 text-[10px] text-muted hover:text-foreground", on && "border-accent text-foreground")}>
              <svg width={34} height={20} viewBox="0 0 34 20" aria-hidden><path d={e.id ? easePath(e.id, 34, 20, 4) : "M4 10H30"} fill="none" stroke="currentColor" strokeWidth={1.5} strokeDasharray={e.id ? undefined : "2 3"} /></svg>
              {e.name}
            </button>
          );
        })}
        <button type="button" role="radio" aria-checked={!!custom} onClick={() => onChange(custom ?? [0.25, 0.1, 0.25, 1])} className={cn("flex flex-col items-center rounded border py-1 text-[10px] text-muted hover:text-foreground", custom && "border-accent text-foreground")}>
          <svg width={34} height={20} viewBox="0 0 34 20" aria-hidden><path d={easePath(custom ?? [0.7, 0, 0.2, 1], 34, 20, 4)} fill="none" stroke="currentColor" strokeWidth={1.5} /></svg>
          Custom
        </button>
      </div>
      {custom && (
        <>
          <svg ref={svg} viewBox={`0 0 ${w} ${h}`} className="w-full rounded border bg-background" aria-label="Custom curve">
            <path d={`M${m} ${m}H${w - m}V${h - m}H${m}Z`} fill="none" stroke="var(--border)" />
            <path d={easePath(custom, w, h, m)} fill="none" stroke="var(--accent)" strokeWidth={2} />
            {([0, 2] as const).map((i) => {
              const [x, y] = at(custom[i], custom[i + 1]!);
              const [x0, y0] = at(i ? 1 : 0, i ? 1 : 0);
              return (
                <g key={i}>
                  <path d={`M${x0} ${y0}L${x} ${y}`} stroke="var(--strong)" />
                  <circle cx={x} cy={y} r={6} fill="var(--foreground)" className="cursor-grab" tabIndex={0} role="slider" aria-label={i ? "Second handle" : "First handle"} aria-valuenow={custom[i]} aria-valuetext={`${custom[i]}, ${custom[i + 1]}`} onPointerDown={drag(i)} onKeyDown={nudge(i)} />
                </g>
              );
            })}
          </svg>
          <div className="flex flex-wrap gap-1">{CURVES.map((c) => <Button key={c.name} size="sm" onClick={() => onChange(c.v)}>{c.name}</Button>)}</div>
        </>
      )}
    </div>
  );
}
