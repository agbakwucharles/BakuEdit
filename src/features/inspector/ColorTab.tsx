import { FolderInput, Save, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import { FILTERS, GRADE } from "@/animations/presets";
import { Button, IconButton, Menu, Select } from "@/components/ui";
import { Group, Line, Reset, useFocus, Value } from "@/features/inspector/controls";
import { track } from "@/lib/drag";
import { LUT, NEUTRAL } from "@/lib/document";
import { apply } from "@/lib/insert";
import { pickFiles } from "@/lib/platform";
import { dropKeys } from "@/lib/props";
import { clamp, cn, fileName, round } from "@/lib/utils";
import { askText } from "@/stores/ask";
import { takeLut, useLibrary } from "@/stores/library";
import { savePreset, usePresets } from "@/stores/presets";
import { change, settle, useProject } from "@/stores/project";
import { attempt, toast } from "@/stores/toasts";
import type { Clip, Grade } from "@/types/project";

const share = { by: 100, digits: 0 };
const grade = (label: string, f: (g: Grade, c: Clip) => void, merge?: string) => change(label, (c) => {
  const g = structuredClone(c.grade ?? NEUTRAL) as Grade;
  f(g, c);
  c.grade = g;
}, merge);
export function ColorTab() {
  const { clip } = useFocus();
  const selection = useProject((s) => s.selection);
  const presets = usePresets((s) => s.list).filter((p) => p.kind === "look" && p.body.grade);
  const luts = useLibrary((s) => s.assets).filter((a) => a.kind === "lut" && a.path);
  const g = clip.grade;
  const groups = [...new Set(GRADE.map((x) => x.group))];
  return (
    <>
      <Group title="Filter">
        <Line label="Look"><Select label="Filter" className="flex-1" value={g?.filter ?? ""} onChange={(v) => grade("Filter", (x, c) => {
          if (v) x.filter = v;
          else { delete x.filter; dropKeys(c, "grade.filter"); }
        })} options={[{ value: "", label: "None" }, ...FILTERS.map((f) => ({ value: f.id, label: f.name }))]} /></Line>
        {g?.filter && <Value path="grade.filter" label="Strength" scale={{ min: 0, max: 1, step: 0.01, neutral: 1, ...share, unit: "%" }} />}
        <div className="flex gap-1.5">
          <Button size="sm" className="flex-1" disabled={!g} onClick={() => void askText("Save the colors as a preset", clip.name).then((n) => n && attempt(async () => (await savePreset("look", n, { grade: g }), toast("Saved the preset.", "ok"))))}><Save />Save colors</Button>
          <Menu trigger={<Button size="sm" className="flex-1" disabled={!presets.length}>Your presets</Button>} items={presets.map((p) => ({ label: p.name, onSelect: () => apply({ kind: "preset", id: p.id }, selection) }))} />
        </div>
      </Group>
      {groups.map((name) => {
        const list = GRADE.filter((x) => x.group === name);
        return (
          <Group key={name} title={name === "Color" ? "Color and white balance" : name === "Balance" ? "Red, green and blue" : name} action={<Reset label={`Reset ${name.toLowerCase()}`} paths={list.map((x) => `grade.${x.key}`)} run={(c) => list.forEach((x) => delete c.grade?.values[x.key])} />}>
            {list.map((x) => <Value key={x.key} path={`grade.${x.key}`} label={x.name} scale={{ min: x.min ?? -1, max: 1, step: 0.01, neutral: 0, ...share }} />)}
          </Group>
        );
      })}
      <Curves g={g} />
      <Group title="Color table (.cube)" open={!!g?.lut}>
        <div className="flex items-center gap-1.5">
          <span className="min-w-0 flex-1 truncate text-muted" title={g?.lut}>{g?.lut ? fileName(g.lut) : "None"}</span>
          <Button size="sm" onClick={() => attempt(async () => {
            const [lut] = await pickFiles("Choose a color table", [LUT]);
            if (lut) grade("Color table", (x) => void (x.lut = lut));
          })}><FolderInput />Choose</Button>
          {luts.length > 0 && <Menu trigger={<Button size="sm">Library</Button>} items={luts.map((a) => ({ label: a.name, onSelect: () => attempt(async () => { const lut = await takeLut(a); if (lut) grade("Color table", (x) => void (x.lut = lut)); }) }))} />}
          {g?.lut && <IconButton size="tiny" label="Remove the color table" onClick={() => grade("Color table", (x, c) => { delete x.lut; dropKeys(c, "grade.lut"); })}><Trash2 /></IconButton>}
        </div>
        {g?.lut && <Value path="grade.lut" label="Strength" scale={{ min: 0, max: 1, step: 0.01, neutral: 1, ...share, unit: "%" }} />}
      </Group>
      <div className="p-3"><Button className="w-full" disabled={!g} onClick={() => change("Reset the colors", (c) => {
        for (const p of Object.keys(c.keyframes ?? {})) if (p.startsWith("grade.")) dropKeys(c, p);
        delete c.grade;
      })}>Reset all colors</Button></div>
    </>
  );
}

const CHANNELS = [{ id: "master", name: "All", color: "var(--foreground)" }, { id: "r", name: "Red", color: "#ff5c5c" }, { id: "g", name: "Green", color: "#3fcf78" }, { id: "b", name: "Blue", color: "#5b9dff" }];
type P = [number, number];
/** The same curve through the points as `curve` in `crates/engine/src/scene/color.rs`. It never overshoots. */
export function curveAt(p: P[], x: number): number {
  const n = p.length;
  if (!n) return x;
  if (x <= p[0]![0] || n === 1) return p[0]![1];
  if (x >= p[n - 1]![0]) return p[n - 1]![1];
  const d = p.slice(1).map((b, i) => (b[1] - p[i]![1]) / (b[0] - p[i]![0]));
  const slope = (i: number) => (i === 0 ? d[0]! : i === n - 1 ? d[n - 2]! : d[i - 1]! * d[i]! <= 0 ? 0 : 2 / (1 / d[i - 1]! + 1 / d[i]!));
  const i = p.findIndex((q) => q[0] > x) - 1;
  const [u, v] = [p[i]!, p[i + 1]!];
  const h = v[0] - u[0];
  const t = (x - u[0]) / h;
  return (2 * t ** 3 - 3 * t * t + 1) * u[1] + (t ** 3 - 2 * t * t + t) * h * slope(i) + (3 * t * t - 2 * t ** 3) * v[1] + (t ** 3 - t * t) * h * slope(i + 1);
}
function Curves({ g }: { g?: Grade }) {
  const [ch, setCh] = useState("master");
  const [sel, setSel] = useState<number | null>(null);
  const svg = useRef<SVGSVGElement>(null);
  const S = 200;
  const pts: P[] = g?.curves?.[ch] ?? [[0, 0], [1, 1]];
  const put = (p: P[], merge = true) => grade("Curves", (x) => {
    const flat = p.length === 2 && p[0]![0] === 0 && p[0]![1] === 0 && p[1]![0] === 1 && p[1]![1] === 1;
    const { [ch]: _, ...rest } = x.curves ?? {};
    x.curves = flat ? rest : { ...rest, [ch]: p };
    if (!Object.keys(x.curves).length) delete x.curves;
  }, merge ? `curve ${ch}` : undefined);
  const at = (e: { clientX: number; clientY: number }): P => {
    const r = svg.current!.getBoundingClientRect();
    return [clamp((e.clientX - r.left) / r.width, 0, 1), clamp(1 - (e.clientY - r.top) / r.height, 0, 1)];
  };
  const place = (list: P[], i: number, [x, y]: P): P[] => {
    const lo = i ? list[i - 1]![0] + 0.01 : 0;
    const hi = i < list.length - 1 ? list[i + 1]![0] - 0.01 : 1;
    return list.map((q, j) => (j === i ? [round(i === 0 || i === list.length - 1 ? q[0] : clamp(x, lo, hi)), round(y)] : q));
  };
  const down = (e: React.PointerEvent) => {
    const p = at(e);
    let list = pts;
    let i = pts.findIndex((q) => Math.hypot(q[0] - p[0], q[1] - p[1]) < 0.05);
    if (i < 0) {
      if (pts.length >= 16) return toast("A curve can have up to 16 points.", "warn");
      i = pts.findIndex((q) => q[0] > p[0]);
      if (i <= 0) return;
      list = [...pts.slice(0, i), [round(p[0]), round(p[1])], ...pts.slice(i)];
      put(list);
    }
    setSel(i);
    track(e, (_x, _y, m) => put(place(list, i, at(m))), settle);
  };
  const drop = (i: number) => {
    if (i > 0 && i < pts.length - 1) put(pts.filter((_, j) => j !== i), false);
    setSel(null);
  };
  const color = CHANNELS.find((c) => c.id === ch)!.color;
  return (
    <Group title="Curves" open={!!g?.curves} action={<Reset label="Reset the curves" paths={[]} run={(c) => delete c.grade?.curves} />}>
      <div role="radiogroup" aria-label="Channel" className="flex gap-1">{CHANNELS.map((c) => <button key={c.id} type="button" role="radio" aria-checked={ch === c.id} onClick={() => (setCh(c.id), setSel(null))} className={cn("h-6 flex-1 rounded border text-xs", ch === c.id ? "border-accent" : "text-muted")}>{c.name}{g?.curves?.[c.id] ? " •" : ""}</button>)}</div>
      <svg ref={svg} viewBox={`0 0 ${S} ${S}`} className="aspect-square w-full touch-none rounded border bg-background" onPointerDown={down} aria-label="Curve">
        <path d={`M50 0V${S}M100 0V${S}M150 0V${S}M0 50H${S}M0 100H${S}M0 150H${S}`} stroke="var(--border)" />
        <path d={`M0 ${S}L${S} 0`} stroke="var(--strong)" strokeDasharray="3 4" />
        <path d={Array.from({ length: 65 }, (_, i) => `${i ? "L" : "M"}${(i / 64) * S} ${S - curveAt(pts, i / 64) * S}`).join("")} fill="none" stroke={color} strokeWidth={2} />
        {pts.map((p, i) => (
          <circle key={i} cx={p[0] * S} cy={S - p[1] * S} r={5} fill={sel === i ? "var(--accent)" : "var(--foreground)"} stroke="var(--background)" tabIndex={0} role="slider" aria-label={`Point ${i + 1}`} aria-valuenow={Math.round(p[1] * 100)} aria-valuetext={`${Math.round(p[0] * 100)} to ${Math.round(p[1] * 100)}`}
            onFocus={() => setSel(i)}
            onDoubleClick={() => drop(i)}
            onKeyDown={(e) => {
              if (e.key === "Delete" || e.key === "Backspace") return e.stopPropagation(), drop(i);
              const d = { ArrowLeft: [-0.01, 0], ArrowRight: [0.01, 0], ArrowUp: [0, 0.01], ArrowDown: [0, -0.01] }[e.key];
              if (!d) return;
              e.preventDefault();
              e.stopPropagation();
              put(place(pts, i, [p[0] + d[0]!, clamp(p[1] + d[1]!, 0, 1)]));
            }} />
        ))}
      </svg>
      <p className="text-xs text-faint">Click to add a point, double-click to remove it.</p>
    </Group>
  );
}
