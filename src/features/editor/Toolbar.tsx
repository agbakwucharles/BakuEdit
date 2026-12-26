import { Circle, FilePlus2, FolderOpen, House, Import, LayoutDashboard, Menu as MenuIcon, Redo2, Save, Settings2, SlidersHorizontal, Undo2, Upload } from "lucide-react";
import { Logo } from "@/components/Logo";
import { Button, IconButton, Menu, type MenuItem } from "@/components/ui";
import { JobsButton } from "@/features/editor/Jobs";
import { command, hint, keysOf, showKeys } from "@/lib/commands";
import { duplicateProject, exportCaptions, guard, leaveProject } from "@/lib/document";
import { showFps } from "@/lib/time";
import { askText } from "@/stores/ask";
import { edit, isDirty, useProject } from "@/stores/project";
import { attempt } from "@/stores/toasts";
import { type Layout, LAYOUTS, layoutOf, setLayout, setLayouts, show, useUi } from "@/stores/ui";
import { uid } from "@/lib/utils";

const run = (id: string, more: Partial<MenuItem> = {}): MenuItem => ({ label: command(id).name, keys: showKeys(keysOf(id)), onSelect: command(id).run, ...more });
const Cmd = ({ id, disabled, children }: { id: string; disabled?: boolean; children: React.ReactNode }) => <IconButton label={hint(id)} disabled={disabled} onClick={command(id).run}>{children}</IconButton>;
const Bar = () => <i className="mx-1 h-4 w-px shrink-0 bg-border" />;

export function layoutItems(): MenuItem[] {
  const { layouts, ...ui } = useUi.getState();
  const same = (l: Layout) => (Object.keys(l) as (keyof Layout)[]).every((k) => l[k] === ui[k]);
  return [
    ...LAYOUTS.map((l) => ({ label: l.name, checked: same(l.layout), onSelect: () => setLayout(l.layout) })),
    ...layouts.map((l, i) => ({ label: l.name, separated: i === 0, items: [{ label: "Use", onSelect: () => setLayout(l.layout) }, { label: "Replace with the current one", onSelect: () => setLayouts(layouts.map((x) => (x.id === l.id ? { ...x, layout: layoutOf(useUi.getState()) } : x))) }, { label: "Delete", danger: true, onSelect: () => setLayouts(layouts.filter((x) => x.id !== l.id)) }] })),
    { label: "Save this layout…", separated: true, onSelect: () => void askText("Save the layout").then((name) => name && setLayouts([...useUi.getState().layouts, { id: uid(), name, layout: layoutOf(useUi.getState()) }])) },
    { label: "Library", checked: ui.showLeft, separated: true, onSelect: command("panelLeft").run },
    { label: "Inspector", checked: ui.showRight, onSelect: command("panelRight").run },
    { label: "Mixer", checked: ui.showMixer, onSelect: command("panelMixer").run },
    { label: "Keyframe editor", checked: ui.showCurves, onSelect: command("panelCurves").run },
  ];
}
export function Toolbar() {
  const s = useProject();
  const p = s.project!;
  const dirty = isDirty(s);
  // Items are read from the state when the bar is drawn, and the bar follows the layout.
  useUi((u) => u.layouts);
  useUi((u) => `${u.left}${u.right}${u.bottom}${u.showLeft}${u.showRight}${u.showMixer}${u.showCurves}`);
  const past = s.past[s.past.length - 1];
  const next = s.future[s.future.length - 1];
  const menu: MenuItem[] = [
    { label: "Back to the start", icon: <House />, onSelect: () => guard(leaveProject) },
    run("new", { separated: true }), run("open"), run("save", { separated: true }), run("saveAs"),
    { label: "Duplicate the project", onSelect: () => guard(() => attempt(duplicateProject)) },
    run("archive"),
    run("import", { separated: true }), run("importCaptions"), { label: "Export subtitles…", onSelect: () => attempt(exportCaptions) }, run("record"), run("still"),
    run("projectSettings", { separated: true }), { label: "Save as a template…", onSelect: () => show("saveTemplate") }, { label: "Credits and licenses", onSelect: () => show("credits") }, { label: "Earlier exports", onSelect: () => show("exports") },
    run("shortcuts", { separated: true }), run("settings"),
  ];
  return (
    <header className="flex h-10 shrink-0 items-center gap-0.5 border-b bg-surface px-2">
      <Menu align="start" trigger={<Button variant="ghost" className="mr-1 px-1.5" aria-label="Menu"><Logo className="!size-5" /><MenuIcon /></Button>} items={menu} />
      <Cmd id="new"><FilePlus2 /></Cmd>
      <Cmd id="open"><FolderOpen /></Cmd>
      <Cmd id="save"><Save /></Cmd>
      <Bar />
      <IconButton label={past ? `Undo: ${past.label} (${showKeys(keysOf("undo"))})` : "Nothing to undo"} disabled={!past} onClick={command("undo").run}><Undo2 /></IconButton>
      <IconButton label={next ? `Redo: ${next.label} (${showKeys(keysOf("redo"))})` : "Nothing to redo"} disabled={!next} onClick={command("redo").run}><Redo2 /></IconButton>
      <Bar />
      <Button variant="ghost" onClick={command("import").run}><Import />Import</Button>
      <Button variant="ghost" onClick={() => show("record")}><Circle className="text-accent" />Record</Button>
      <div className="flex min-w-0 flex-1 items-center justify-center gap-2 px-3">
        <button type="button" className="min-w-0 truncate rounded px-1.5 py-0.5 font-medium hover:bg-raised" title={s.file ?? "Not saved yet. Click to rename."} onClick={() => void askText("Name of the project", p.name).then((name) => name?.trim() && edit("Rename the project", (x) => ({ ...x, name: name.trim() })))}>{p.name}</button>
        <span className="shrink-0 text-xs text-faint" role="status">{dirty ? "Not saved" : s.file ? "Saved" : ""}</span>
      </div>
      <Button variant="ghost" className="text-xs tabular-nums" onClick={() => show("project")} aria-label="Project settings"><SlidersHorizontal />{p.settings.width} × {p.settings.height}, {showFps(p.settings.fps)} fps</Button>
      <Menu trigger={<Button variant="ghost" size="icon" aria-label="Layout of the window" title="Layout of the window"><LayoutDashboard /></Button>} items={layoutItems()} />
      <JobsButton />
      <Cmd id="settings"><Settings2 /></Cmd>
      <Button variant="primary" className="ml-1.5" onClick={command("export").run}><Upload />Export</Button>
    </header>
  );
}
