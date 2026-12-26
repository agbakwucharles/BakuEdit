import { FileWarning, FolderOpen, Package, Plus, Settings2, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Logo } from "@/components/Logo";
import { Button, ContextMenu, IconButton, type MenuItem, Tabs, TabsContent, TabsList } from "@/components/ui";
import { PacksPanel } from "@/features/browser/PacksPanel";
import { useSeen } from "@/features/browser/parts";
import { JobsButton } from "@/features/editor/Jobs";
import { TemplateGrid } from "@/features/templates/Templates";
import { command, keysOf, showKeys } from "@/lib/commands";
import { newProject, openProject, type Recent, recoverProject } from "@/lib/document";
import { call } from "@/lib/engine";
import { projectCover, useLoaded } from "@/lib/media";
import { reveal } from "@/lib/platform";
import { clock, seconds } from "@/lib/time";
import { cn, folderOf } from "@/lib/utils";
import { askYes } from "@/stores/ask";
import { attempt, report } from "@/stores/toasts";
import { show } from "@/stores/ui";

interface Recovery { id: string; name: string; path: string | null; at: number }
const SIZES: { name: string; size: [number, number] }[] = [{ name: "Widescreen", size: [1920, 1080] }, { name: "Vertical", size: [1080, 1920] }, { name: "Square", size: [1080, 1080] }, { name: "Portrait", size: [1080, 1350] }, { name: "Photo", size: [1620, 1080] }, { name: "Cinema", size: [2560, 1080] }];
const when = (t: number) => new Date(t).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

export function Home() {
  const [recent, setRecent] = useState<Recent[] | null>(null);
  const [lost, setLost] = useState<Recovery[]>([]);
  const load = useCallback(() => {
    void Promise.all([call<Recent[]>("projectRecent"), call<Recovery[]>("projectRecoverable")]).then(([r, l]) => (setRecent(r), setLost(l)), report);
  }, []);
  useEffect(load, [load]);
  return (
    <div className="flex h-full flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b bg-surface px-5">
        <Logo className="size-8" />
        <div className="mr-auto"><h1 className="text-base leading-tight font-semibold">BakuEdit</h1><p className="text-xs text-muted">Your vision. Your timeline. No limits.</p></div>
        <Button onClick={() => attempt(() => openProject())}><FolderOpen />Open…</Button>
        <JobsButton />
        <IconButton label={`Settings (${showKeys(keysOf("settings"))})`} onClick={command("settings").run}><Settings2 /></IconButton>
      </header>
      <main className="flex min-h-0 flex-1">
        <section aria-label="New project" className="flex w-64 shrink-0 flex-col gap-2 overflow-y-auto border-r bg-surface p-4">
          <Button variant="primary" className="h-9" onClick={() => newProject()}><Plus />New project</Button>
          <p className="mt-3 text-xs font-medium text-muted">Or choose a shape</p>
          <div className="grid grid-cols-2 gap-1.5">
            {SIZES.map(({ name, size: [w, h] }) => {
              const k = 26 / Math.max(w, h);
              return (
                <button key={name} type="button" onClick={() => newProject("Untitled", { width: w, height: h })} className="flex flex-col items-center gap-1 rounded border py-2 hover:border-strong hover:bg-raised">
                  <span className="flex h-7 items-center"><span className="rounded-[2px] border-2 border-strong" style={{ width: w * k, height: h * k }} /></span>
                  <span className="text-xs">{name}</span>
                  <span className="text-[10px] text-faint tabular-nums">{w} × {h}</span>
                </button>
              );
            })}
          </div>
          <Button className="mt-2" onClick={() => show("record")}>Record screen or camera…</Button>
          <p className="mt-auto pt-6 text-xs text-faint">Everything stays on this computer. BakuEdit only goes online when you ask it to.</p>
        </section>
        <Tabs defaultValue="recent" className="flex min-w-0 flex-1 flex-col">
          <TabsList items={[{ value: "recent", label: "Projects" }, { value: "templates", label: "Templates" }, { value: "packs", label: "Sound packs" }]} className="px-4" />
          <TabsContent value="recent" className="min-h-0 flex-1 overflow-y-auto p-4">
            {lost.map((r) => (
              <div key={r.id} role="alert" className="mb-3 flex items-center gap-3 rounded border border-warn/50 bg-warn/10 px-3 py-2">
                <FileWarning className="size-4 shrink-0 text-warn" aria-hidden />
                <p className="min-w-0 flex-1">“{r.name || "Untitled"}” has changes from {when(r.at)} that were not saved.</p>
                <Button size="sm" variant="primary" onClick={() => attempt(() => recoverProject(r.id))}>Recover</Button>
                <Button size="sm" onClick={() => void askYes("Discard the changes?", `The unsaved changes of “${r.name || "Untitled"}” are deleted. The saved file stays as it is.`, "Discard", true).then((ok) => ok && attempt(async () => (await call("projectDiscard", { id: r.id }), load())))}>Discard</Button>
              </div>
            ))}
            <div className="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-3">
              {recent?.map((r) => <Card key={r.path} r={r} changed={load} />)}
            </div>
            {recent?.length === 0 && <div className="flex flex-col items-center gap-3 py-20 text-center text-muted"><p>Your projects appear here. Start with an empty one, or choose a template.</p></div>}
          </TabsContent>
          <TabsContent value="templates" className="flex min-h-0 flex-1 flex-col"><TemplateGrid min={190} className="px-2" /></TabsContent>
          <TabsContent value="packs" className="flex min-h-0 flex-1 flex-col"><PacksPanel /></TabsContent>
        </Tabs>
      </main>
    </div>
  );
}
function Card({ r, changed }: { r: Recent; changed: () => void }) {
  const [ref, seen] = useSeen<HTMLDivElement>();
  const { value } = useLoaded(projectCover, seen && r.exists ? r.path : undefined, r.path);
  const forget = () => attempt(async () => (await call("projectForget", { path: r.path }), changed()));
  const items = (): MenuItem[] => [
    { label: "Open", disabled: !r.exists, onSelect: () => attempt(() => openProject(r.path)) },
    { label: "Show the file", disabled: !r.exists, onSelect: () => attempt(() => reveal(r.path)) },
    { label: "Remove from this list", separated: true, onSelect: forget },
  ];
  return (
    <ContextMenu items={items}>
      <div ref={ref} className="group relative">
        <button type="button" disabled={!r.exists} onClick={() => attempt(() => openProject(r.path))} title={r.path} data-recent={r.name} className={cn("w-full overflow-hidden rounded border bg-surface text-left hover:border-strong", !r.exists && "opacity-60")}>
          <div className="flex aspect-video items-center justify-center bg-[#0b0b0c]">{value ? <img src={value} alt="" className="max-h-full max-w-full" /> : <Package className="size-6 text-faint" aria-hidden />}</div>
          <div className="px-2.5 py-2">
            <div className="truncate font-medium">{r.name}</div>
            <div className="truncate text-xs text-faint">{r.exists ? [r.info.duration !== undefined && clock(seconds(r.info.duration)), r.info.width && `${r.info.width} × ${r.info.height}`, when(r.opened)].filter(Boolean).join(" · ") : `Not found in ${folderOf(r.path)}`}</div>
          </div>
        </button>
        <IconButton label="Remove from this list" size="tiny" onClick={forget} className="absolute top-1 right-1 bg-black/60 text-white opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"><Trash2 /></IconButton>
      </div>
    </ContextMenu>
  );
}
