import { Trash2 } from "lucide-react";
import { useState } from "react";
import { ANIMATIONS, EFFECTS, FILTERS, TEXTS, TRANSITIONS } from "@/animations/presets";
import { Button, IconButton } from "@/components/ui";
import { Chips, Grid, matches, Nothing, SearchBox, Tile, useSeen } from "@/features/browser/parts";
import { framesOf, type SampleKind, useSample } from "@/features/browser/samples";
import { LAYERS, STICKERS, add } from "@/lib/insert";
import { askText } from "@/stores/ask";
import { type Preset, removePreset, savePreset, usePresets } from "@/stores/presets";
import { focused, useProject } from "@/stores/project";
import { attempt } from "@/stores/toasts";
import { useUi } from "@/stores/ui";
import { SHAPES } from "@/types/project";

function Sample({ kind, id }: { kind: SampleKind; id: string }) {
  const [ref, seen] = useSeen<HTMLDivElement>();
  const url = useSample(kind, id, seen);
  const n = framesOf(kind);
  return <div ref={ref} className={n > 1 ? "sample absolute inset-0" : "absolute inset-0 bg-cover"} style={{ ...(url ? { backgroundImage: `url(${url})` } : {}), "--frames": n } as React.CSSProperties} />;
}
const ANIMATION_KINDS = [{ id: "in", name: "Entrance" }, { id: "out", name: "Exit" }, { id: "loop", name: "Loop" }];
const SETS: Record<SampleKind, { list: { id: string; name: string; category?: string }[]; label: string; hint: string }> = {
  animation: { list: ANIMATIONS.map((a) => ({ ...a, category: ANIMATION_KINDS.find((k) => k.id === a.category)!.name })), label: "Search animations", hint: "Use on the selected clips" },
  transition: { list: TRANSITIONS, label: "Search transitions", hint: "Use at the start of the selected clips" },
  effect: { list: EFFECTS, label: "Search effects", hint: "Add to the selected clips" },
  filter: { list: FILTERS, label: "Search filters", hint: "Use on the selected clips" },
  text: { list: TEXTS, label: "Search text styles", hint: "Add at the playhead" },
};
export function PresetPanel({ kind }: { kind: SampleKind }) {
  const { list, label, hint } = SETS[kind];
  const [q, setQ] = useState("");
  const [cat, setCat] = useState("all");
  const favorites = useUi((s) => s.favorites);
  const cats = [...new Set(list.map((x) => x.category).filter((c) => c !== undefined))];
  const shown = list.filter((x) => matches(q, x.name, x.category) && (cat === "all" || (cat === "favorites" ? favorites.has(`${kind}:${x.id}`) : x.category === cat)));
  return (
    <>
      <SearchBox label={label} value={q} onChange={setQ} />
      <Chips label="Category" value={cat} onChange={setCat} items={[{ id: "all", name: "All" }, { id: "favorites", name: "Favorites" }, ...cats.map((c) => ({ id: c, name: c }))]} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <Grid min={kind === "text" ? 116 : 104}>
          {shown.map((x) => <Tile key={x.id} what={{ kind, id: x.id }} name={x.name} picture={<Sample kind={kind} id={x.id} />} add={() => add({ kind, id: x.id })} addLabel={hint} favorite={kind} wide />)}
        </Grid>
        {!shown.length && <Nothing>Nothing matches.</Nothing>}
      </div>
    </>
  );
}

const ICON: Record<string, React.ReactNode> = {
  rectangle: <rect x="15" y="25" width="70" height="50" rx="3" />, ellipse: <ellipse cx="50" cy="50" rx="36" ry="30" />, triangle: <path d="M50 18 L86 80 H14 Z" />, star: <path d="M50 12 L61 38 L90 40 L68 58 L75 86 L50 70 L25 86 L32 58 L10 40 L39 38 Z" />, polygon: <path d="M50 14 L86 40 L72 82 H28 L14 40 Z" />,
  line: <path d="M14 47 H86 V53 H14 Z" />, arrow: <path d="M12 44 H62 V28 L90 50 L62 72 V56 H12 Z" />, heart: <path d="M50 84 C6 52 18 18 38 22 Q48 24 50 36 Q52 24 62 22 C82 18 94 52 50 84 Z" />, ring: <path fillRule="evenodd" d="M50 16 A34 34 0 1 0 50 84 A34 34 0 1 0 50 16 M50 30 A20 20 0 1 1 50 70 A20 20 0 1 1 50 30" />, bubble: <path d="M20 22 H80 Q88 22 88 30 V60 Q88 68 80 68 H50 L30 86 L33 68 H20 Q12 68 12 60 V30 Q12 22 20 22 Z" />,
};
const LAYER: Record<string, React.ReactNode> = { adjustment: <path d="M50 14 A36 36 0 0 0 50 86 Z M50 14 A36 36 0 0 1 50 86 V80 A30 30 0 0 0 50 20 Z" />, solid: <rect x="12" y="22" width="76" height="56" />, gradient: <rect x="12" y="22" width="76" height="56" fill="url(#g)" /> };
export function ShapesPanel() {
  const [q, setQ] = useState("");
  const pic = (inner: React.ReactNode) => (
    <svg viewBox="0 0 100 100" className="size-full p-3" fill="#ef2f2f" aria-hidden>
      <defs><linearGradient id="g"><stop stopColor="#ef2f2f" /><stop offset="1" stopColor="#3b1a7a" /></linearGradient></defs>
      {inner}
    </svg>
  );
  return (
    <>
      <SearchBox label="Search shapes and layers" value={q} onChange={setQ} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <Grid min={84}>
          {LAYERS.filter((l) => matches(q, l.name, l.hint)).map((l) => <Tile key={l.id} what={{ kind: "layer", id: l.id }} name={l.name} picture={pic(LAYER[l.id])} add={() => add({ kind: "layer", id: l.id })} addLabel={l.hint} />)}
          {SHAPES.filter((s) => matches(q, s)).map((s) => <Tile key={s} what={{ kind: "shape", id: s }} name={s[0]!.toUpperCase() + s.slice(1)} picture={pic(ICON[s])} add={() => add({ kind: "shape", id: s })} addLabel="Add at the playhead" />)}
        </Grid>
      </div>
    </>
  );
}
export function StickersPanel() {
  const [q, setQ] = useState("");
  const [only, setOnly] = useState("all");
  const favorites = useUi((s) => s.favorites);
  return (
    <>
      <SearchBox label="Search stickers" value={q} onChange={setQ} />
      <Chips label="Category" value={only} onChange={setOnly} items={[{ id: "all", name: "All" }, { id: "favorites", name: "Favorites" }]} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <Grid min={76}>
          {STICKERS.filter((s) => matches(q, s.name, ...s.tags) && (only === "all" || favorites.has(`sticker:${s.id}`))).map((s) => (
            // The drawings are part of the app, not of a project.
            <Tile key={s.id} what={{ kind: "sticker", id: s.id }} name={s.name} favorite="sticker" picture={<div className="absolute inset-2 [&_svg]:size-full" aria-hidden dangerouslySetInnerHTML={{ __html: s.svg }} />} add={() => add({ kind: "sticker", id: s.id })} addLabel="Add at the playhead" />
          ))}
        </Grid>
      </div>
    </>
  );
}

const KINDS: Record<Preset["kind"], string> = { look: "Effects and color", text: "Text style", animation: "Animation", export: "Export" };
/** Presets that the user made from clips */
export function UserPresets() {
  const list = usePresets((s) => s.list);
  const { project, seq, selection } = useProject((s) => s);
  const c = focused(project, seq, selection)?.clip;
  const save = (kind: "look" | "text" | "animation") =>
    void askText("Save as preset", c?.name).then((name) => {
      if (!name || !c) return;
      const { content: _c, words: _w, ...style } = c.text ?? { content: "" };
      const body = kind === "look" ? { effects: c.effects, grade: c.grade } : kind === "text" ? { text: style, animations: c.animations, effects: c.effects } : { animations: c.animations, keyframes: c.keyframes };
      attempt(() => savePreset(kind, name, body));
    });
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex flex-wrap gap-1 border-b p-2">
        <Button size="sm" disabled={!c?.effects?.length && !c?.grade} onClick={() => save("look")}>Save effects and color</Button>
        <Button size="sm" disabled={!c?.text} onClick={() => save("text")}>Save text style</Button>
        <Button size="sm" disabled={!c || (!Object.keys(c.animations).length && !c.keyframes)} onClick={() => save("animation")}>Save animation</Button>
      </div>
      <ul className="min-h-0 flex-1 overflow-y-auto p-2">
        {list.filter((p) => p.kind !== "export").map((p) => (
          <li key={p.id} className="flex items-center gap-2 rounded px-2 py-1 hover:bg-raised">
            <button type="button" className="min-w-0 flex-1 text-left" onClick={() => add({ kind: "preset", id: p.id })} title="Use on the selected clips">
              <span className="block truncate">{p.name}</span>
              <span className="text-xs text-faint">{KINDS[p.kind]}{p.pack && ` · from the pack ${p.pack}`}</span>
            </button>
            {!p.pack && <IconButton label={`Delete ${p.name}`} onClick={() => attempt(() => removePreset(p.id))}><Trash2 /></IconButton>}
          </li>
        ))}
      </ul>
      {!list.some((p) => p.kind !== "export") && <Nothing>Select a clip that looks the way you like, and save its effects, text style or animation to use them again.</Nothing>}
    </div>
  );
}
