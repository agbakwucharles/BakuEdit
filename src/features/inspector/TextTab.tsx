import { AlignCenter, AlignLeft, AlignRight, Bold, CaseUpper, FolderInput, Italic, Paperclip } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import { Button, Checkbox, Dialog, IconButton, Input, Select, Textarea } from "@/components/ui";
import { Color, Group, Line, Plain, useFocus } from "@/features/inspector/controls";
import { matches } from "@/features/browser/parts";
import { call } from "@/lib/engine";
import { pickFiles } from "@/lib/platform";
import { SECOND } from "@/lib/time";
import { cn, plural } from "@/lib/utils";
import { change, edit, here } from "@/stores/project";
import { attempt, report, toast } from "@/stores/toasts";
import * as ops from "@/timeline/ops";
import { type Clip, REVEALS, type Reveal, type Shape, SHAPES, type TextStyle } from "@/types/project";
import { layersBeside } from "@/lib/tools";

const useFonts = create<{ list: string[] }>(() => ({ list: [] }));
export const loadFonts = async () => useFonts.setState({ list: await call<string[]>("fonts") });
const WEIGHTS = [["100", "Thin"], ["200", "Extra light"], ["300", "Light"], ["400", "Regular"], ["500", "Medium"], ["600", "Semibold"], ["700", "Bold"], ["800", "Extra bold"], ["900", "Black"]].map(([value, label]) => ({ value: value!, label: label! }));
const REVEAL: Record<(typeof REVEALS)[number], string> = { type: "Typewriter", fade: "Fade", rise: "Rise", pop: "Pop", slide: "Slide", blur: "Blur", wave: "Wave" };
const percent = { by: 100, unit: "%", digits: 1 };

function FontPicker({ value, onPick }: { value: string; onPick: (f: string) => void }) {
  const list = useFonts((s) => s.list);
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  useEffect(() => {
    if (!list.length) loadFonts().catch(report);
  }, [list.length]);
  const shown = useMemo(() => list.filter((f) => matches(q, f)), [list, q]);
  const add = () => attempt(async () => {
    const [path] = await pickFiles("Add a font", [{ name: "Fonts", extensions: ["ttf", "otf", "ttc"] }]);
    if (!path) return;
    const names = await call<string[]>("fontAdd", { path });
    await loadFonts();
    if (names[0]) onPick(names[0]);
    toast(`Added ${names.join(", ")}.`, "ok");
  });
  return (
    <>
      <Button className="min-w-0 flex-1 justify-start" onClick={() => setOpen(true)} aria-label={`Font: ${value}`}><span className="truncate" style={{ fontFamily: `"${value}"` }}>{value}</span></Button>
      <IconButton label="Add a font file" onClick={add}><FolderInput /></IconButton>
      <Dialog open={open} onClose={() => setOpen(false)} title="Choose a font" description="The first ones come with BakuEdit. The others are installed on this computer, and other computers may not have them.">
        <Input type="search" autoFocus aria-label="Search fonts" placeholder="Search fonts" value={q} onChange={(e) => setQ(e.target.value)} />
        <ul className="rows mt-2 max-h-[50vh] overflow-y-auto">
          {shown.map((f) => <li key={f}><button type="button" className={cn("flex w-full items-baseline gap-3 rounded px-2 py-1.5 text-left hover:bg-raised", f === value && "bg-raised")} onClick={() => (onPick(f), setOpen(false))}><span className="text-base" style={{ fontFamily: `"${f}"` }}>{f}</span></button></li>)}
        </ul>
      </Dialog>
    </>
  );
}

export function TextTab() {
  const { clip, project } = useFocus();
  if (clip.text) return <TextStyleEditor t={clip.text} clip={clip} height={project.settings.height} />;
  if (clip.shape) return <ShapeEditor s={clip.shape} height={project.settings.height} />;
  return (
    <Group title="Color">
      <Line label="Fill"><Color label="Color" value={clip.color ?? "#000000"} onChange={(v) => v && change("Color", (c) => void (c.color = v), "solid")} /></Line>
    </Group>
  );
}
function TextStyleEditor({ t, clip, height }: { t: TextStyle; clip: Clip; height: number }) {
  const set = (label: string, v: Partial<TextStyle>, merge?: string) => change(label, (c) => {
    if (!c.text) return;
    Object.assign(c.text, v);
    for (const [k, x] of Object.entries(v)) if (x === undefined) delete c.text[k as "background"];
    if (v.content !== undefined) c.name = v.content.split("\n")[0]!.slice(0, 40);
  }, merge);
  const caption = clip.kind === "caption";
  const r = t.reveal;
  const reveal = (v: Partial<Reveal> | null, merge?: string) => set("Text animation", { reveal: v ? { unit: "word", style: "rise", duration: SECOND * 0.4, stagger: SECOND * 0.08, exit: false, ...r, ...v } : undefined }, merge);
  return (
    <>
      <Group title="Text">
        <Textarea aria-label="Text" className="min-h-18" value={t.content} spellCheck onChange={(e) => set("Text", { content: e.target.value }, "text")} />
        <Line label="Font"><FontPicker value={t.font} onPick={(font) => set("Font", { font })} /></Line>
        <Line label="Weight">
          <Select label="Weight" className="min-w-0 flex-1" value={String(Math.round(t.weight / 100) * 100)} onChange={(v) => set("Weight", { weight: Number(v) })} options={WEIGHTS} />
          <IconButton label="Bold" aria-pressed={t.weight >= 700} onClick={() => set("Weight", { weight: t.weight >= 700 ? 400 : 700 })}><Bold /></IconButton>
          <IconButton label="Italic" aria-pressed={t.italic} onClick={() => set("Italic", { italic: !t.italic })}><Italic /></IconButton>
          <IconButton label="Capital letters" aria-pressed={t.uppercase} onClick={() => set("Capital letters", { uppercase: !t.uppercase })}><CaseUpper /></IconButton>
        </Line>
        <Plain label="Size" value={t.size} scale={{ min: 0.01, max: 0.5, step: 0.001, by: height, unit: "px", hard: [0.005, 2] }} onChange={(size) => set("Size", { size }, "size")} />
        <Line label="Color"><Color label="Text color" value={t.color} onChange={(v) => v && set("Text color", { color: v }, "color")} /></Line>
        <Line label="Gradient to"><Color clear label="Second color" value={t.gradient} onChange={(v) => set("Gradient", { gradient: v }, "gradient")} /></Line>
        {t.gradient && <Plain label="Direction" value={t.gradientAngle} scale={{ min: 0, max: 360, step: 1, unit: "°", neutral: 90 }} onChange={(gradientAngle) => set("Gradient", { gradientAngle }, "angle")} />}
      </Group>
      <Group title="Paragraph">
        <Line label="Align">
          {(["left", "center", "right"] as const).map((a) => <IconButton key={a} label={{ left: "Left", center: "Centered", right: "Right" }[a]} aria-pressed={t.align === a} onClick={() => set("Align", { align: a })}>{a === "left" ? <AlignLeft /> : a === "center" ? <AlignCenter /> : <AlignRight />}</IconButton>)}
          <Select label="Grows" className="ml-auto" value={t.valign} onChange={(v) => set("Align", { valign: v as TextStyle["valign"] })} options={[{ value: "top", label: "Grows down" }, { value: "middle", label: "Grows both ways" }, { value: "bottom", label: "Grows up" }]} />
        </Line>
        <Plain label="Line length" value={t.width} scale={{ min: 0.05, max: 1.5, step: 0.005, neutral: 0.8, ...percent }} onChange={(width) => set("Line length", { width }, "width")} />
        <Plain label="Letter space" value={t.letterSpacing} scale={{ min: -0.2, max: 1, step: 0.005, neutral: 0, ...percent }} onChange={(letterSpacing) => set("Letter spacing", { letterSpacing }, "letters")} />
        <Plain label="Line space" value={t.lineHeight} scale={{ min: 0.6, max: 3, step: 0.01, neutral: 1.2, digits: 2 }} onChange={(lineHeight) => set("Line spacing", { lineHeight }, "lines")} />
      </Group>
      <Group title="Outline and shadow" open={t.outline > 0 || t.shadow > 0 || t.shadowX !== 0}>
        <Plain label="Outline" value={t.outline} scale={{ min: 0, max: 0.4, step: 0.005, neutral: 0, ...percent }} onChange={(outline) => set("Outline", { outline }, "outline")} />
        {t.outline > 0 && <Line label="Color"><Color label="Outline color" value={t.outlineColor} onChange={(v) => v && set("Outline", { outlineColor: v }, "outline c")} /></Line>}
        <Plain label="Shadow" value={t.shadow} scale={{ min: 0, max: 1, step: 0.01, neutral: 0, ...percent }} onChange={(shadow) => set("Shadow", { shadow }, "shadow")} />
        <Plain label="Shift right" value={t.shadowX} scale={{ min: -0.5, max: 0.5, step: 0.005, neutral: 0, ...percent }} onChange={(shadowX) => set("Shadow", { shadowX }, "shadow x")} />
        <Plain label="Shift down" value={t.shadowY} scale={{ min: -0.5, max: 0.5, step: 0.005, neutral: 0.05, ...percent }} onChange={(shadowY) => set("Shadow", { shadowY }, "shadow y")} />
        <Line label="Color"><Color label="Shadow color" value={t.shadowColor} onChange={(v) => v && set("Shadow", { shadowColor: v }, "shadow c")} /></Line>
      </Group>
      <Group title="Background" open={!!t.background}>
        <Line label="Color"><Color clear label="Background color" value={t.background} onChange={(v) => set("Background", { background: v }, "background")} /></Line>
        {t.background && (
          <>
            <Plain label="Margin" value={t.padding} scale={{ min: 0, max: 2, step: 0.01, neutral: 0.35, ...percent }} onChange={(padding) => set("Background", { padding }, "padding")} />
            <Plain label="Corners" value={t.radius} scale={{ min: 0, max: 1.5, step: 0.01, neutral: 0.15, ...percent }} onChange={(radius) => set("Background", { radius }, "radius")} />
            <Line label="Stripe"><Color clear label="Stripe color" value={t.accent} onChange={(v) => set("Stripe", { accent: v }, "accent")} /></Line>
            {t.accent && <Line label="Side"><Select label="Side of the stripe" className="flex-1" value={t.accentSide} onChange={(v) => set("Stripe", { accentSide: v as TextStyle["accentSide"] })} options={[{ value: "left", label: "Left" }, { value: "right", label: "Right" }, { value: "top", label: "Top" }, { value: "bottom", label: "Bottom" }]} /></Line>}
          </>
        )}
      </Group>
      <Group title="Letter by letter" open={!!r}>
        <Line label="Effect"><Select label="Effect" className="flex-1" value={r?.style ?? ""} onChange={(v) => reveal(v ? { style: v } : null)} options={[{ value: "", label: "None" }, ...REVEALS.map((x) => ({ value: x, label: REVEAL[x] }))]} /></Line>
        {r && (
          <>
            <Line label="Unit"><Select label="Unit" className="flex-1" value={r.unit} onChange={(v) => reveal({ unit: v as Reveal["unit"] })} options={[{ value: "char", label: "Each letter" }, { value: "word", label: "Each word" }, { value: "line", label: "Each line" }]} /></Line>
            <Plain label="Length" value={r.duration / SECOND} scale={{ min: 0.05, max: 3, step: 0.05, digits: 2, unit: "s", neutral: 0.4 }} onChange={(v) => reveal({ duration: Math.round(v * SECOND) }, "reveal d")} />
            <Plain label="Delay" value={r.stagger / SECOND} scale={{ min: 0, max: 1, step: 0.01, digits: 2, unit: "s", neutral: 0.08 }} onChange={(v) => reveal({ stagger: Math.round(v * SECOND) }, "reveal s")} />
            <Checkbox checked={r.exit} onCheckedChange={(v) => reveal({ exit: v === true })}>Disappear the same way at the end</Checkbox>
          </>
        )}
      </Group>
      <Group title="Highlight each word" open={!!t.words?.length || !!t.highlight}>
        <Line label="Color"><Color clear label="Color of the spoken word" value={t.highlight} onChange={(v) => set("Highlight", { highlight: v }, "highlight")} /></Line>
        <Line label="Box"><Color clear label="Box behind the spoken word" value={t.highlightBackground} onChange={(v) => set("Highlight", { highlightBackground: v }, "highlight b")} /></Line>
        <Button size="sm" onClick={() => {
          const n = t.content.split(/\s+/).filter(Boolean).length;
          set("Word times", { words: Array.from({ length: n }, (_, i) => Math.round((clip.duration * i) / n)) });
        }}>Spread the words evenly over the clip</Button>
        {!!t.words?.length && <p className="text-xs text-faint">{plural(t.words.length, "word has", "words have")} a time. Captions from speech bring exact ones.</p>}
      </Group>
      {!caption && <Attach clip={clip} />}
    </>
  );
}
/** Groups a text with the clip below it, so that both move together. */
function Attach({ clip }: { clip: Clip }) {
  const { project } = useFocus();
  const [to, setTo] = useState("");
  const around = layersBeside(clip.id).filter((c) => c.kind === "media" || c.kind === "sequence");
  const partner = clip.group ? here().s.tracks.flatMap((t) => t.clips).filter((c) => c.group === clip.group && c.id !== clip.id) : [];
  return (
    <Group title="Attach to a clip" open={partner.length > 0}>
      {partner.length ? (
        <>
          <p className="text-xs text-muted">Moves together with {partner.map((c) => c.name || c.kind).join(", ")}.</p>
          <Button size="sm" onClick={() => edit("Detach the text", (p, seq) => ops.group(p, seq, [clip.id], false))}>Detach</Button>
        </>
      ) : around.length ? (
        <div className="flex gap-1.5">
          <Select label="Clip" className="min-w-0 flex-1" value={to || around[0]!.id} onChange={setTo} options={around.map((c) => ({ value: c.id, label: c.name || ops.mediaOf(project, c)?.name || c.kind }))} />
          <Button size="md" onClick={() => edit("Attach the text", (p, seq) => ops.group(p, seq, [clip.id, to || around[0]!.id], true))}><Paperclip />Attach</Button>
        </div>
      ) : <p className="text-xs text-faint">There is no clip at the same time.</p>}
      <p className="text-xs text-faint">To follow something inside of a video, select the video and use “Follow something in the picture”.</p>
    </Group>
  );
}
function ShapeEditor({ s, height }: { s: Shape; height: number }) {
  const set = (label: string, v: Partial<Shape>, merge?: string) => change(label, (c) => void (c.shape && Object.assign(c.shape, v)), merge);
  return (
    <Group title="Shape">
      <Line label="Kind"><Select label="Shape" className="flex-1" value={s.kind} onChange={(v) => set("Shape", { kind: SHAPES.find((x) => x === v)! })} options={SHAPES.map((x) => ({ value: x, label: x[0]!.toUpperCase() + x.slice(1) }))} /></Line>
      <Plain label="Width" value={s.w} scale={{ min: 0.01, max: 2, step: 0.005, by: height, unit: "px", hard: [0.002, 10] }} onChange={(w) => set("Width", { w }, "shape w")} />
      <Plain label="Height" value={s.h} scale={{ min: 0.01, max: 2, step: 0.005, by: height, unit: "px", hard: [0.002, 10] }} onChange={(h) => set("Height", { h }, "shape h")} />
      <Line label="Fill"><Color clear label="Fill" value={s.fill} onChange={(v) => set("Fill", { fill: v ?? null }, "fill")} /></Line>
      {s.fill && <Line label="Gradient to"><Color clear label="Second color" value={s.fill2} onChange={(v) => set("Gradient", { fill2: v ?? null }, "fill2")} /></Line>}
      {s.fill && s.fill2 && <Plain label="Direction" value={s.angle} scale={{ min: 0, max: 360, step: 1, unit: "°", neutral: 90 }} onChange={(angle) => set("Gradient", { angle }, "shape angle")} />}
      <Line label="Outline"><Color clear label="Outline" value={s.stroke} onChange={(v) => set("Outline", { stroke: v ?? null }, "stroke")} /></Line>
      {s.stroke && <Plain label="Thickness" value={s.strokeWidth} scale={{ min: 0, max: 0.1, step: 0.001, by: height, unit: "px" }} onChange={(strokeWidth) => set("Outline", { strokeWidth }, "stroke w")} />}
      {(s.kind === "rectangle" || s.kind === "bubble") && <Plain label="Corners" value={s.radius} scale={{ min: 0, max: 0.5, step: 0.005, neutral: 0, by: 100, unit: "%" }} onChange={(radius) => set("Corners", { radius }, "shape r")} />}
      {(s.kind === "polygon" || s.kind === "star") && <Plain label="Points" value={s.sides} scale={{ min: 3, max: 16, step: 1, neutral: 5 }} onChange={(v) => set("Points", { sides: Math.round(v) }, "sides")} />}
    </Group>
  );
}
