import { FileQuestion, FolderSearch } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, Dialog, Field, Input, Switch } from "@/components/ui";
import { ExportDialog, ExportHistory, Side } from "@/features/export/ExportDialog";
import { Color } from "@/features/inspector/controls";
import { Recorder } from "@/features/record/Recorder";
import { SettingsDialog } from "@/features/settings/Settings";
import { SaveTemplate } from "@/features/templates/SaveTemplate";
import { UseTemplate } from "@/features/templates/UseTemplate";
import { decide, findMissing, openBackup, replaceFile } from "@/lib/document";
import { call } from "@/lib/engine";
import { pickFolder, pickSave } from "@/lib/platform";
import { parseFps, showFps } from "@/lib/time";
import { plural, safeName } from "@/lib/utils";
import { edit, useProject } from "@/stores/project";
import { attempt, report, toast } from "@/stores/toasts";
import { show, useUi } from "@/stores/ui";
import type { Project, Rate } from "@/types/project";

const close = () => show(null);
export function Dialogs() {
  const modal = useUi((s) => s.modal);
  const open = useProject((s) => !!s.project);
  useEffect(() => {
    // The list of shortcuts is a page of the settings.
    if (modal === "shortcuts") useUi.setState({ modal: "settings", page: "shortcuts" });
  }, [modal]);
  if (modal === "settings") return <SettingsDialog />;
  if (modal === "record") return <Recorder />;
  if (modal === "useTemplate") return <UseTemplate />;
  if (modal === "exports") return <ExportHistory />;
  if (!open) return null;
  if (modal === "export") return <ExportDialog />;
  if (modal === "project") return <ProjectSettings />;
  if (modal === "relink") return <Relink />;
  if (modal === "credits") return <Credits />;
  if (modal === "saveTemplate") return <SaveTemplate />;
  if (modal === "leave") return <Leave />;
  return null;
}
function Leave() {
  const name = useProject((s) => s.project?.name);
  const [busy, setBusy] = useState(false);
  const go = (what: "save" | "discard") => (setBusy(true), attempt(() => decide(what).finally(() => setBusy(false))));
  return (
    <Dialog open onClose={close} title={`Save “${name}”?`} description="It has changes that are not in the file yet." footer={<><Button variant="danger" className="mr-auto" disabled={busy} onClick={() => go("discard")}>Do not save</Button><Button onClick={close}>Cancel</Button><Button variant="primary" busy={busy} onClick={() => go("save")}>Save</Button></>} />
  );
}

const SHAPES: { name: string; ratio: [number, number] }[] = [{ name: "16:9", ratio: [16, 9] }, { name: "9:16", ratio: [9, 16] }, { name: "1:1", ratio: [1, 1] }, { name: "4:5", ratio: [4, 5] }, { name: "3:2", ratio: [3, 2] }, { name: "21:9", ratio: [21, 9] }];
const even = (n: number) => Math.round(n / 2) * 2;
/** Keeps the short side, so that the sharpness stays about the same. */
export function shaped(s: { width: number; height: number }, [a, b]: [number, number]): { width: number; height: number } {
  const short = Math.min(s.width, s.height);
  return a >= b ? { width: even((short * a) / b), height: even(short) } : { width: even(short), height: even((short * b) / a) };
}
function ProjectSettings() {
  const project = useProject((s) => s.project)!;
  const [s, setS] = useState(project.settings);
  const [name, setName] = useState(project.name);
  const [rate, setRate] = useState(showFps(s.fps));
  const [backups, setBackups] = useState<[string, number][]>([]);
  useEffect(() => void call<[string, number][]>("projectBackups", { id: project.id }).then(setBackups, report), [project.id]);
  const fps = parseFps(rate);
  const save = () => {
    const settings = { ...s, fps: fps as Rate };
    if (JSON.stringify(settings) !== JSON.stringify(project.settings) || name !== project.name) edit("Project settings", (p): Project => ({ ...p, name: name.trim() || p.name, settings }));
    close();
  };
  return (
    <Dialog open size="lg" onClose={close} title="Project settings" footer={<><Button onClick={close}>Cancel</Button><Button variant="primary" disabled={!fps} onClick={save}>Apply</Button></>}>
      <div className="grid grid-cols-2 gap-4">
        <Field label="Name" className="col-span-2"><Input value={name} onChange={(e) => setName(e.target.value)} /></Field>
        <div className="col-span-2">
          <span className="text-xs font-medium text-muted">Shape</span>
          <div className="mt-1 flex flex-wrap gap-1.5">
            {SHAPES.map((x) => {
              const [a, b] = x.ratio;
              const on = Math.abs(s.width / s.height - a / b) < 0.01;
              const k = 22 / Math.max(a, b);
              return <Button key={x.name} aria-pressed={on} className="aria-pressed:border-accent" onClick={() => setS({ ...s, ...shaped(s, x.ratio) })}><span className="rounded-[2px] border-2 border-strong" style={{ width: a * k, height: b * k }} />{x.name}</Button>;
            })}
          </div>
        </div>
        <div className="flex flex-col gap-1"><span className="text-xs font-medium text-muted">Width and height</span><span className="flex items-center gap-1.5"><Side label="Width" value={s.width} onChange={(width) => setS({ ...s, width })} />×<Side label="Height" value={s.height} onChange={(height) => setS({ ...s, height })} /></span></div>
        <Field label="Frames per second" error={fps ? null : "Enter a number from 1 to 240."}><Input value={rate} list="rates" onChange={(e) => setRate(e.target.value)} /><datalist id="rates">{["23.976", "24", "25", "29.97", "30", "50", "59.94", "60"].map((x) => <option key={x} value={x} />)}</datalist></Field>
        <div className="flex flex-col gap-1"><span className="text-xs font-medium text-muted">Background</span><span className="flex items-center gap-1.5"><Color label="Background" value={s.background} onChange={(v) => v && setS({ ...s, background: v.slice(0, 7) })} /></span></div>
        <div className="flex items-end gap-2 pb-1"><Switch label="Limiter" checked={s.limiter} onCheckedChange={(limiter) => setS({ ...s, limiter })} /><span>Keep the mix below −1 dB</span></div>
        <p className="col-span-2 text-xs text-faint">Positions and sizes are stored as shares of the canvas, so clips keep their places when the shape changes. Clips stay where they are when the frame rate changes.</p>
        {backups.length > 0 && (
          <div className="col-span-2 border-t pt-3">
            <span className="text-xs font-medium text-muted">Earlier versions</span>
            <ul className="mt-1 max-h-40 divide-y overflow-y-auto rounded border">{backups.map(([path, at]) => <li key={path} className="flex items-center px-3 py-1"><span className="flex-1 tabular-nums">{new Date(at).toLocaleString()}</span><Button size="sm" onClick={() => attempt(() => openBackup(path))}>Go back to it</Button></li>)}</ul>
            <p className="mt-1 text-xs text-faint">Each save keeps the version before. Going back changes the file only when you save again.</p>
          </div>
        )}
        {project.origin && <p className="col-span-2 text-xs text-faint">Made from the template “{project.origin.name}” by {project.origin.author}, {project.origin.license}.</p>}
      </div>
    </Dialog>
  );
}
function Relink() {
  const { project, missing, changed } = useProject((s) => s);
  const [busy, setBusy] = useState(false);
  const list = project!.media.filter((m) => missing.includes(m.id) || changed.includes(m.id) || m.placeholder);
  const search = () => attempt(async () => {
    const folder = await pickFolder("Folder to search");
    if (!folder) return;
    setBusy(true);
    try {
      const n = await findMissing(folder);
      toast(n ? `Found ${plural(n, "file")}.` : "None of the files is in this folder.", n ? "ok" : "warn");
    } finally {
      setBusy(false);
    }
  });
  return (
    <Dialog open size="lg" onClose={close} title="Find missing files" description="Files that were moved or renamed. BakuEdit recognizes them by their content, so the name does not matter." footer={<><Button className="mr-auto" busy={busy} disabled={!missing.length && !changed.length} onClick={search}><FolderSearch />Search a folder…</Button><Button variant="primary" onClick={close}>Done</Button></>}>
      {list.length ? (
        <ul className="divide-y rounded border">
          {list.map((m) => (
            <li key={m.id} className="flex items-center gap-3 px-3 py-2">
              <FileQuestion className="size-4 shrink-0 text-warn" aria-hidden />
              <div className="min-w-0 flex-1"><div className="truncate">{m.name}</div><div className="truncate text-xs text-faint" title={m.path}>{m.placeholder ? "Empty place of a template" : changed.includes(m.id) ? `Has changed: ${m.path}` : `Was at ${m.path}`}</div></div>
              {changed.includes(m.id) && <Button size="sm" onClick={() => useProject.setState({ changed: changed.filter((x) => x !== m.id) })}>Use as it is</Button>}
              <Button size="sm" onClick={() => attempt(() => replaceFile(m.id))}>Choose…</Button>
            </li>
          ))}
        </ul>
      ) : <p className="py-6 text-center text-muted">All files are there.</p>}
    </Dialog>
  );
}
function Credits() {
  const project = useProject((s) => s.project)!;
  const [text, setText] = useState("");
  useEffect(() => void call<string>("projectCredits", { project }).then(setText, report), [project]);
  return (
    <Dialog open size="lg" onClose={close} title="Credits and licenses" description="Everything in this project that comes from a library" footer={<><Button onClick={() => void navigator.clipboard.writeText(text).then(() => toast("Copied.", "ok"), report)}>Copy</Button><Button onClick={() => attempt(async () => {
      const path = await pickSave("Save the credits", `${safeName(project.name)} credits.txt`, { name: "Text", extensions: ["txt"] });
      if (path) { await call("projectCreditsSave", { project, path }); toast("Saved the credits.", "ok"); }
    })}>Save…</Button><Button variant="primary" onClick={close}>Done</Button></>}>
      <pre className="selectable text-xs whitespace-pre-wrap">{text}</pre>
    </Dialog>
  );
}
