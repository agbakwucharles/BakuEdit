import { Play, Trash2 } from "lucide-react";
import { useState } from "react";
import { ANIMATIONS, animationDef, defaults, TRANSITIONS, transitionDef } from "@/animations/presets";
import { Button, IconButton, Select } from "@/components/ui";
import { EasePicker, Group, Plain, useFocus } from "@/features/inspector/controls";
import { framesOf, useSample } from "@/features/browser/samples";
import { frame, SECOND, seconds, ticks } from "@/lib/time";
import { beatTimes } from "@/lib/tools";
import { play, seek } from "@/stores/player";
import { change, edit, here, useProject } from "@/stores/project";
import { toast } from "@/stores/toasts";
import * as ops from "@/timeline/ops";
import type { Animation, Clip, Transition } from "@/types/project";

const SLOTS = [{ id: "in", name: "Entrance" }, { id: "out", name: "Exit" }, { id: "loop", name: "Loop" }] as const;
type Slot = (typeof SLOTS)[number]["id"];

export function AnimateTab() {
  const { clip } = useFocus();
  return (
    <>
      {SLOTS.map((s) => <OneAnimation key={s.id} slot={s.id} name={s.name} clip={clip} />)}
      <OneTransition side="in" clip={clip} />
      <OneTransition side="out" clip={clip} />
    </>
  );
}
/** Plays the part of the clip where something happens. */
const watch = (c: Clip, slot: Slot, d: number) => {
  seek(slot === "out" ? Math.max(c.start, ops.end(c) - d - SECOND / 5) : c.start);
  void play(1);
};
function OneAnimation({ slot, name, clip }: { slot: Slot; name: string; clip: Clip }) {
  const a = clip.animations[slot];
  const def = a && animationDef(a.preset);
  const [curve, setCurve] = useState(false);
  const picture = useSample("animation", a?.preset ?? "", !!def);
  const set = (v: Partial<Animation>, merge?: string) => change(`${name} animation`, (c) => {
    const x = c.animations[slot];
    if (!x) return;
    Object.assign(x, v);
    if ("ease" in v && v.ease === undefined) delete x.ease;
  }, merge && `${slot} ${merge}`);
  const pick = (id: string) => change(`${name} animation`, (c) => {
    const d = animationDef(id);
    if (!d) delete c.animations[slot];
    else c.animations[slot] = { intensity: 1, direction: 0, repeat: 0, ...c.animations[slot], props: undefined, preset: id, duration: Math.min(c.duration, c.animations[slot]?.duration ?? ticks(d.duration)) };
  });
  const long = seconds(clip.duration);
  return (
    <Group title={name} open={!!a} action={a && <span className="flex"><IconButton label="Play it" size="tiny" onClick={() => watch(clip, slot, a.duration)}><Play /></IconButton><IconButton label={`Remove the ${name.toLowerCase()}`} size="tiny" onClick={() => pick("")}><Trash2 /></IconButton></span>}>
      <div className="flex items-center gap-2">
        {picture && <div className="tile h-9 w-16 shrink-0 overflow-hidden rounded" tabIndex={-1}><div className="sample size-full" style={{ backgroundImage: `url(${picture})`, "--frames": framesOf("animation") } as React.CSSProperties} /></div>}
        <Select label={`${name} animation`} className="min-w-0 flex-1" value={a?.preset ?? ""} onChange={pick} options={[{ value: "", label: "None" }, ...(a && !def ? [{ value: a.preset, label: "Own animation" }] : []), ...ANIMATIONS.filter((x) => x.category === slot).map((x) => ({ value: x.id, label: x.name }))]} />
      </div>
      {a && (
        <>
          <Plain label={slot === "loop" ? "One round" : "Length"} value={seconds(a.duration)} scale={{ min: 0.1, max: Math.max(1, Math.min(10, long)), step: 0.05, digits: 2, unit: "s", neutral: def?.duration, hard: [0.03, Math.max(long, 0.1)] }} onChange={(v) => set({ duration: ticks(v) }, "length")} />
          <Plain label="Intensity" value={a.intensity} scale={{ min: 0, max: 3, step: 0.05, neutral: 1, by: 100, unit: "%", hard: [0, 10] }} onChange={(intensity) => set({ intensity }, "intensity")} />
          <Plain label="Direction" value={a.direction} scale={{ min: -180, max: 180, step: 5, neutral: 0, unit: "°" }} onChange={(direction) => set({ direction }, "direction")} />
          {slot === "loop" && <Plain label="Rounds" value={a.repeat} scale={{ min: 0, max: 20, step: 1, neutral: 0, hard: [0, 1000] }} onChange={(v) => set({ repeat: Math.round(v) }, "repeat")} />}
          {slot === "loop" && a.repeat === 0 && <p className="text-xs text-faint">0 rounds: it goes on until the clip ends.</p>}
          <Button size="sm" aria-expanded={curve} onClick={() => setCurve(!curve)}>Easing</Button>
          {curve && <EasePicker auto="Designed" value={a.ease} onChange={(e) => set({ ease: e }, "ease")} />}
          {slot === "loop" && <Beat clip={clip} onBeat={(d) => set({ duration: d })} />}
        </>
      )}
    </Group>
  );
}
/** Makes one round as long as the distance between beats. */
function Beat({ clip, onBeat }: { clip: Clip; onBeat: (d: number) => void }) {
  const go = (n: number) => {
    const { p, seq } = here();
    const b = beatTimes(p, seq).filter((t) => t >= clip.start - SECOND && t <= ops.end(clip) + SECOND);
    const gaps = b.slice(1).map((t, i) => t - b[i]!).filter((d) => d > SECOND / 5).sort((x, y) => x - y);
    const d = gaps[Math.floor(gaps.length / 2)];
    if (!d) return toast("Find the beats of the music first: select the music clip and open the Audio tab.", "warn");
    onBeat(d * n);
  };
  return <div className="flex items-center gap-1.5"><span className="flex-1 text-muted">In time with the music</span>{[1, 2, 4].map((n) => <Button key={n} size="sm" onClick={() => go(n)}>{n} beat{n > 1 ? "s" : ""}</Button>)}</div>;
}
function OneTransition({ side, clip }: { side: "in" | "out"; clip: Clip }) {
  const { project } = useFocus();
  const seq = useProject((s) => s.seq);
  const [curve, setCurve] = useState(false);
  const s = ops.sequence(project, seq);
  const t = side === "in" ? clip.transitionIn : clip.transitionOut;
  const prev = side === "in" ? ops.before(s, clip.id) : undefined;
  const picture = useSample("transition", t?.kind ?? "", !!t);
  const def = t && transitionDef(t.kind);
  const max = ops.maxTransition(s, clip.id, side);
  const lack = side === "in" ? ops.handleShortage(project, seq, clip.id) : 0;
  const one = frame(project.settings.fps);
  // The end of a clip that touches the next one belongs to the transition of the next clip.
  const f = ops.findClip(s, clip.id);
  const next = side === "out" && f?.track.clips.find((c) => c.start === ops.end(clip) && c.transitionIn);
  const name = side === "in" ? (prev ? "Transition from the clip before" : "Transition at the start") : "Transition at the end";
  const put = (v: Transition | undefined, merge?: string) => edit("Transition", (p, q) => ops.setTransition(p, q, clip.id, side, v), { merge: merge && `${side} ${merge}` });
  if (next) return null;
  return (
    <Group title={name} open={!!t} action={t && <span className="flex"><IconButton label="Play it" size="tiny" onClick={() => (seek(Math.max(0, (side === "in" ? clip.start : ops.end(clip)) - t.duration)), void play(1))}><Play /></IconButton><IconButton label="Remove the transition" size="tiny" onClick={() => put(undefined)}><Trash2 /></IconButton></span>}>
      <div className="flex items-center gap-2">
        {picture && <div className="tile h-9 w-16 shrink-0 overflow-hidden rounded" tabIndex={-1}><div className="sample size-full" style={{ backgroundImage: `url(${picture})`, "--frames": framesOf("transition") } as React.CSSProperties} /></div>}
        <Select label={name} className="min-w-0 flex-1" value={t?.kind ?? ""} onChange={(v) => put(v ? { kind: v, duration: t?.duration ?? SECOND / 2, ease: t?.ease ?? "easeInOut", params: defaults(transitionDef(v)) } : undefined)} options={[{ value: "", label: "None" }, ...TRANSITIONS.map((x) => ({ value: x.id, label: x.name }))]} />
      </div>
      {t && (
        <>
          <Plain label="Length" value={seconds(t.duration)} scale={{ min: 0.05, max: Math.max(0.2, Math.min(5, seconds(max))), step: 0.05, digits: 2, unit: "s", neutral: 0.5 }} onChange={(v) => put({ ...t, duration: ticks(v) }, "length")} />
          {def?.params.map((p) => <Plain key={p.key} label={p.name} value={t.params[p.key] ?? p.default} scale={{ min: p.min, max: p.max, neutral: p.default, digits: p.max - p.min > 20 ? 0 : 2, unit: p.max === 360 ? "°" : undefined }} onChange={(v) => put({ ...t, params: { ...t.params, [p.key]: v } }, p.key)} />)}
          {lack > one && <p className="text-xs text-warn">{seconds(lack).toFixed(2)} s of spare material is missing at the cut. The last picture stands still for that long.{prev ? " Trim the clips to leave some." : ""}</p>}
          <Button size="sm" aria-expanded={curve} onClick={() => setCurve(!curve)}>Easing</Button>
          {curve && <EasePicker value={t.ease} onChange={(e) => put({ ...t, ease: e ?? "linear" }, "ease")} />}
        </>
      )}
    </Group>
  );
}
