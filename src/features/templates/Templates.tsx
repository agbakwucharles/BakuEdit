import { FolderInput, Plus, RectangleHorizontal, RectangleVertical, Square } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Button, ContextMenu, type MenuItem } from "@/components/ui";
import { Chips, Heart, matches, Nothing, SearchBox, useSeen } from "@/features/browser/parts";
import { guard, receive, TEMPLATE } from "@/lib/document";
import { bytes, call } from "@/lib/engine";
import { cover, useLoaded } from "@/lib/media";
import { pickFiles, pickSave } from "@/lib/platform";
import { clock, seconds } from "@/lib/time";
import { getTemplate, type TemplateInfo } from "@/lib/templates";
import { cn, plural, safeName } from "@/lib/utils";
import { askYes } from "@/stores/ask";
import { attempt, report, toast } from "@/stores/toasts";
import { show, useUi } from "@/stores/ui";

export function useTemplates(): { list: TemplateInfo[]; ready: boolean } {
  const [state, set] = useState<{ list: TemplateInfo[]; ready: boolean }>({ list: [], ready: false });
  useEffect(() => {
    const load = () => void call<TemplateInfo[]>("templates").then((list) => set({ list, ready: true }), report);
    load();
    window.addEventListener("templates", load);
    return () => window.removeEventListener("templates", load);
  }, []);
  return state;
}
export const templatesChanged = () => window.dispatchEvent(new Event("templates"));
export const chooseTemplate = (id: string) => guard(() => show("useTemplate", id));
export const importTemplate = async () => void (await receive(await pickFiles("Import a template", [TEMPLATE], true)));
export async function exportTemplate(id: string, name: string): Promise<void> {
  const path = await pickSave("Export the template", `${safeName(name)}.bakutemplate`, TEMPLATE);
  if (!path) return;
  await call("templateExport", { template: await getTemplate(id), path });
  toast(`Wrote ${name}.`, "ok");
}

const FRAMES = 12;
/** Twelve moments of the template in one picture, drawn once someone points at it */
const motion = new Map<string, Promise<string>>();
const preview = (id: string): Promise<string> => {
  let r = motion.get(id);
  if (!r) {
    r = getTemplate(id).then(async (t) => {
      const { project: p } = t;
      const [w, h] = [p.settings.width, p.settings.height];
      const k = 240 / Math.max(w, h);
      const d = p.sequences.find((s) => s.id === p.root)!.tracks.reduce((m, x) => x.clips.reduce((n, c) => Math.max(n, c.start + c.duration), m), 0);
      return URL.createObjectURL(new Blob([await bytes("sheet", { project: p, sequence: p.root, times: Array.from({ length: FRAMES }, (_, i) => Math.round((d * (i + 0.5)) / FRAMES)), width: Math.round(w * k), height: Math.round(h * k) })], { type: "image/png" }));
    });
    r.catch(() => motion.delete(id));
    motion.set(id, r);
  }
  return r;
};
export function TemplateCard({ t, onUse }: { t: TemplateInfo; onUse: () => void }) {
  const [ref, seen] = useSeen<HTMLDivElement>();
  const [near, setNear] = useState(false);
  const { value } = useLoaded(cover, seen ? t.id : undefined, t.id);
  const moving = useLoaded(preview, near ? t.id : undefined, t.id).value;
  const Shape = t.width === t.height ? Square : t.width > t.height ? RectangleHorizontal : RectangleVertical;
  const ratio = `${t.width} / ${t.height}`;
  const items = (): MenuItem[] => [
    { label: "Use the template", onSelect: onUse },
    { label: "Export…", onSelect: () => attempt(() => exportTemplate(t.id, t.name)) },
    { label: "Delete", danger: true, separated: true, disabled: !t.own, onSelect: () => void askYes("Delete the template?", `“${t.name}” is removed from this computer. Projects that were made with it stay.`, "Delete", true).then((ok) => ok && attempt(async () => (await call("templateRemove", { id: t.id }), templatesChanged()))) },
  ];
  return (
    <ContextMenu items={items}>
      <div ref={ref} className="group relative overflow-hidden rounded border bg-surface hover:border-strong" onPointerEnter={() => setNear(true)}>
        <button type="button" className="tile block w-full text-left" aria-label={`Use ${t.name}`} onFocus={() => setNear(true)} onClick={onUse} data-template={t.id}>
          <div className="relative flex aspect-video items-center justify-center overflow-hidden bg-[#0b0b0c]">
            {value && <img src={value} alt="" className={cn("max-h-full max-w-full", moving && near && "[.tile:hover_&]:opacity-0")} />}
            {moving && <div className="sample absolute h-full opacity-0 [.tile:focus-visible_&]:opacity-100 [.tile:hover_&]:opacity-100" style={{ aspectRatio: ratio, maxWidth: "100%", backgroundImage: `url(${moving})`, "--frames": FRAMES } as React.CSSProperties} />}
            <span className="absolute right-1 bottom-1 rounded bg-black/70 px-1 text-[10px] text-white tabular-nums">{clock(seconds(t.duration))}</span>
          </div>
          <div className="px-2 py-1.5">
            <div className="flex items-center gap-1.5"><Shape className="size-3.5 shrink-0 text-faint" aria-hidden /><span className="truncate" title={t.name}>{t.name}</span></div>
            <div className="truncate text-xs text-faint" title={t.description}>{plural(t.slots, "file")}, {plural(t.fields, "text")}{t.own ? ` · by ${t.author}` : ""}</div>
          </div>
        </button>
        <Heart kind="template" id={t.id} name={t.name} className="absolute top-1 right-1 bg-black/60 text-white opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 aria-pressed:opacity-100" />
      </div>
    </ContextMenu>
  );
}
export function TemplateGrid({ min = 150, className }: { min?: number; className?: string }) {
  const { list, ready } = useTemplates();
  const favorites = useUi((s) => s.favorites);
  const [q, setQ] = useState("");
  const [cat, setCat] = useState("all");
  const cats = useMemo(() => [...new Set(list.map((t) => t.category))].sort(), [list]);
  const shown = list.filter((t) => matches(q, t.name, t.description, t.category, ...t.tags) && (cat === "all" || (cat === "favorites" ? favorites.has(`template:${t.id}`) : cat === "own" ? t.own : t.category === cat)));
  return (
    <div className={cn("flex min-h-0 flex-1 flex-col", className)}>
      <SearchBox label="Search templates" value={q} onChange={setQ}>
        <Button onClick={() => attempt(importTemplate)}><FolderInput />Import</Button>
      </SearchBox>
      <Chips label="Category" value={cat} onChange={setCat} items={[{ id: "all", name: "All" }, { id: "favorites", name: "Favorites" }, { id: "own", name: "Yours" }, ...cats.map((c) => ({ id: c, name: c }))]} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="grid gap-2 p-2" style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${min}px, 1fr))` }}>
          {shown.map((t) => <TemplateCard key={t.id} t={t} onUse={() => chooseTemplate(t.id)} />)}
        </div>
        {ready && !shown.length && <Nothing>{cat === "own" ? "Save a project as a template, or import a .bakutemplate file." : "Nothing matches."}</Nothing>}
      </div>
    </div>
  );
}
export const TemplatePanel = () => (
  <>
    <div className="shrink-0 border-b p-2"><Button className="w-full" onClick={() => show("saveTemplate")}><Plus />Make a template from this project</Button></div>
    <TemplateGrid min={130} />
  </>
);
