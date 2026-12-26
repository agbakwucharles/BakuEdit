import { ChevronDown, Copy, Eye, EyeOff, GripVertical, Plus, RotateCcw, Save, Trash2 } from "lucide-react";
import { useState } from "react";
import { defaults, effectDef, EFFECTS } from "@/animations/presets";
import { Button, IconButton, Menu } from "@/components/ui";
import { useFocus, Value } from "@/features/inspector/controls";
import { track } from "@/lib/drag";
import { apply } from "@/lib/insert";
import { dropKeys } from "@/lib/props";
import { clamp, cn, uid } from "@/lib/utils";
import { askText } from "@/stores/ask";
import { savePreset, usePresets } from "@/stores/presets";
import { change, useProject } from "@/stores/project";
import { attempt, toast } from "@/stores/toasts";
import { useUi } from "@/stores/ui";
import type { Clip, Effect } from "@/types/project";

const HEAD = 30;
const forget = (c: Clip, id: string) => {
  for (const p of Object.keys(c.keyframes ?? {})) if (p.startsWith(`fx.${id}.`)) dropKeys(c, p);
};
export function EffectsTab() {
  const { clip } = useFocus();
  const list = clip.effects ?? [];
  const selection = useProject((s) => s.selection);
  const presets = usePresets((s) => s.list).filter((p) => p.kind === "look");
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const [drag, setDrag] = useState<{ id: string; to: number } | null>(null);
  const move = (id: string, to: number) => change("Reorder effects", (c) => {
    const l = [...(c.effects ?? [])];
    const from = l.findIndex((e) => e.id === id);
    if (from < 0) return;
    l.splice(clamp(to, 0, l.length - 1), 0, l.splice(from, 1)[0]!);
    c.effects = l;
  });
  const groups = [...new Set(EFFECTS.map((e) => e.category ?? "Other"))];
  return (
    <div className="flex flex-col gap-2 p-3">
      <div className="flex gap-1.5">
        <Menu align="start" trigger={<Button className="flex-1"><Plus />Add an effect</Button>} items={groups.map((g) => ({ label: g, items: EFFECTS.filter((e) => (e.category ?? "Other") === g).map((e) => ({ label: e.name, onSelect: () => apply({ kind: "effect", id: e.id }, selection) })) }))} />
        <Menu trigger={<Button aria-label="Your presets"><Save /></Button>} items={[
          { label: "Save effects and color as a preset…", disabled: !list.length && !clip.grade, onSelect: () => void askText("Save as preset", clip.name).then((n) => n && attempt(async () => (await savePreset("look", n, { effects: clip.effects, grade: clip.grade }), toast("Saved the preset.", "ok")))) },
          ...presets.map((p, i) => ({ label: p.name, separated: i === 0, onSelect: () => apply({ kind: "preset", id: p.id }, selection) })),
        ]} />
      </div>
      {!list.length && <p className="py-4 text-center text-muted">No effects yet. They are applied from top to bottom.</p>}
      <ul className="flex flex-col gap-1.5">
        {list.map((e, i) => (
          <One key={e.id} e={e} i={i} n={list.length} open={!closed.has(e.id)} target={drag?.to === i && drag.id !== e.id} dragging={drag?.id === e.id}
            toggle={() => setClosed((s) => new Set(s.has(e.id) ? [...s].filter((x) => x !== e.id) : [...s, e.id]))}
            move={(to) => move(e.id, to)}
            onGrip={(ev) => {
              const rows = [...ev.currentTarget.closest("ul")!.children].map((x) => x.getBoundingClientRect());
              let to = i;
              track(ev, (_x, _y, m) => {
                const at = rows.findIndex((r) => m.clientY < r.top + Math.min(r.height, HEAD * 2) / 2 + HEAD / 2);
                to = at < 0 ? rows.length - 1 : at;
                setDrag({ id: e.id, to });
              }, (moved) => (setDrag(null), moved && to !== i && move(e.id, to)));
            }} />
        ))}
      </ul>
      <Button variant="ghost" size="sm" onClick={() => useUi.setState({ section: "effects", showLeft: true })}>See all effects with previews</Button>
    </div>
  );
}
function One({ e, i, n, open, toggle, move, onGrip, target, dragging }: { e: Effect; i: number; n: number; open: boolean; toggle: () => void; move: (to: number) => void; onGrip: (e: React.PointerEvent) => void; target: boolean; dragging: boolean }) {
  const def = effectDef(e.kind);
  const name = def?.name ?? e.kind;
  const edit = (label: string, f: (c: Clip, l: Effect[]) => Effect[]) => change(label, (c) => void (c.effects = f(c, c.effects ?? [])));
  return (
    <li className={cn("rounded border bg-surface", target && "border-accent", dragging && "opacity-50", !e.enabled && "text-faint")}>
      <div className="flex h-7.5 items-center pr-1">
        <button type="button" aria-label={`Move ${name}`} title="Drag, or press the arrow keys" className="flex h-full w-5 cursor-grab items-center justify-center text-faint" onPointerDown={onGrip} onKeyDown={(k) => {
          const d = k.key === "ArrowUp" ? -1 : k.key === "ArrowDown" ? 1 : 0;
          if (!d || i + d < 0 || i + d >= n) return;
          k.preventDefault();
          move(i + d);
        }}><GripVertical className="size-3.5" /></button>
        <button type="button" aria-expanded={open} onClick={toggle} className="flex min-w-0 flex-1 items-center gap-1 text-left"><ChevronDown className={cn("size-3.5 text-faint", !open && "-rotate-90")} aria-hidden /><span className="truncate">{name}</span></button>
        <IconButton size="tiny" label={e.enabled ? `Turn ${name} off` : `Turn ${name} on`} onClick={() => edit("Effect on or off", (_c, l) => l.map((x) => (x.id === e.id ? { ...x, enabled: !e.enabled } : x)))}>{e.enabled ? <Eye /> : <EyeOff />}</IconButton>
        <IconButton size="tiny" label={`Reset ${name}`} onClick={() => edit("Reset effect", (c, l) => (forget(c, e.id), l.map((x) => (x.id === e.id ? { ...x, params: defaults(def) } : x))))}><RotateCcw /></IconButton>
        <IconButton size="tiny" label={`Duplicate ${name}`} onClick={() => edit("Duplicate effect", (_c, l) => l.flatMap((x) => (x.id === e.id ? [x, { ...x, id: uid(), params: { ...x.params } }] : [x])))}><Copy /></IconButton>
        <IconButton size="tiny" label={`Delete ${name}`} onClick={() => change("Delete effect", (c) => {
          forget(c, e.id);
          c.effects = c.effects?.filter((x) => x.id !== e.id);
          if (!c.effects?.length) delete c.effects;
        })}><Trash2 /></IconButton>
      </div>
      {open && (
        <div className="flex flex-col px-2.5 pb-1.5">
          {def ? def.params.map((p) => <Value key={p.key} path={`fx.${e.id}.${p.key}`} label={p.name} scale={{ min: p.min, max: p.max, neutral: p.default, digits: p.max - p.min > 20 ? 0 : 2, unit: p.max === 360 ? "°" : undefined }} />) : <p className="text-xs text-warn">This version of BakuEdit does not have this effect. It is kept in the project.</p>}
        </div>
      )}
    </li>
  );
}
