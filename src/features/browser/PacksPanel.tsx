import { Download, FolderInput, PackagePlus, Pause, RefreshCw, RotateCcw, Trash2 } from "lucide-react";
import { useState } from "react";
import { Badge, Button, Checkbox, Dialog, Field, IconButton, Input, Menu, Select } from "@/components/ui";
import { Nothing } from "@/features/browser/parts";
import { PACK, receive } from "@/lib/document";
import { call } from "@/lib/engine";
import { pickFiles, pickSave } from "@/lib/platform";
import { bytes, extension, fileName, plural, safeName } from "@/lib/utils";
import { askYes } from "@/stores/ask";
import { cancelJob, job, useJobs } from "@/stores/jobs";
import { downloadPack, fetchCatalog, loadLibrary, type Pack, useLibrary } from "@/stores/library";
import { usePresets } from "@/stores/presets";
import { useSettings } from "@/stores/settings";
import { attempt, toast } from "@/stores/toasts";
import { openSettings } from "@/stores/ui";

/** Removes a pack. When projects use its sounds, the user hears about it first. */
export async function removePack(p: Pick<Pack, "id" | "name">): Promise<void> {
  if (!(await askYes(`Delete ${p.name}?`, "Its files are removed from this computer. You can install the pack again later.", "Delete", true))) return;
  const users = await call<string[]>("libraryRemove", { pack: p.id, asset: null, force: false });
  if (users.length) {
    if (!(await askYes("Projects use this pack", `These projects would miss sounds: ${users.join(", ")}.`, "Delete anyway", true))) return;
    await call("libraryRemove", { pack: p.id, asset: null, force: true });
  }
  await loadLibrary();
  toast(`Deleted ${p.name}.`, "ok");
}
function Row({ p }: { p: Pack }) {
  const id = useLibrary((s) => s.loading[`pack:${p.id}`]);
  const j = useJobs((s) => (id === undefined ? undefined : s.list.find((x) => x.id === id)));
  return (
    <li className="border-b p-2.5" data-pack={p.id}>
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-1.5"><span className="truncate font-medium">{p.name}</span>{p.installed && <Badge tone="ok">Installed</Badge>}{p.update && <Badge tone="warn">Update</Badge>}</div>
          <p className="mt-0.5 text-xs text-muted">{p.description}</p>
          <p className="mt-0.5 text-xs text-faint">{[`Version ${p.installed ?? p.version}`, plural(p.assetIds.length, "asset"), bytes(p.installed ? p.bytes : p.size), p.author].join(" · ")}</p>
        </div>
        {id !== undefined ? (
          <IconButton label="Pause the download" onClick={() => attempt(() => cancelJob(id))}><Pause /></IconButton>
        ) : (
          <>
            {p.remote && (!p.installed || p.update) && <Button size="sm" onClick={() => void downloadPack(p)}>{p.update ? <RotateCcw /> : <Download />}{p.update ? `Update to ${p.version}` : bytes(p.size)}</Button>}
            {p.installed && <IconButton label={`Delete ${p.name}`} onClick={() => attempt(() => removePack(p))}><Trash2 /></IconButton>}
          </>
        )}
      </div>
      {j && (
        <div className="mt-2">
          <div role="progressbar" aria-label={`Download of ${p.name}`} aria-valuenow={Math.round((j.progress ?? 0) * 100)} className="h-1 overflow-hidden rounded bg-raised"><div className="h-full bg-accent" style={{ width: `${(j.progress ?? 0) * 100}%` }} /></div>
          <span className="text-xs text-faint">{j.detail || "Starting"}</span>
        </div>
      )}
    </li>
  );
}
export function PacksPanel() {
  const { packs, fetched, ready } = useLibrary();
  const url = useSettings((s) => s.catalogUrl);
  const [build, setBuild] = useState(false);
  const used = packs.reduce((n, p) => n + p.bytes, 0);
  return (
    <>
      <div className="flex shrink-0 gap-1.5 border-b p-2">
        <Button className="max-w-60 min-w-0 flex-1 px-1.5" onClick={() => attempt(async () => receive(await pickFiles("Install asset packs", [PACK], true)))}><FolderInput />Install a file</Button>
        <Button className="max-w-60 min-w-0 flex-1 px-1.5" onClick={() => setBuild(true)}><PackagePlus />Build a pack</Button>
        <IconButton label={url ? "Look for packs online" : "No online library is set"} disabled={!url} onClick={() => void fetchCatalog()}><RefreshCw /></IconButton>
      </div>
      <ul className="min-h-0 flex-1 overflow-y-auto">
        {[...packs].sort((a, b) => Number(!!b.installed) - Number(!!a.installed) || a.name.localeCompare(b.name)).map((p) => <Row key={p.id} p={p} />)}
        {ready && !packs.length && <Nothing>No pack is installed.</Nothing>}
      </ul>
      <p className="shrink-0 border-t px-2.5 py-1.5 text-xs text-faint">
        {bytes(used)} on this computer.{" "}
        {url ? (fetched ? `List from ${new Date(fetched).toLocaleDateString()}.` : "The online list was not loaded yet.") : <>No online library is set. <button type="button" className="underline" onClick={() => openSettings("library")}>Set one</button></>}
      </p>
      {build && <Build onClose={() => setBuild(false)} />}
    </>
  );
}

interface Entry { path: string; name: string; kind: string; category: string }
const KINDS = [{ value: "music", label: "Music" }, { value: "sfx", label: "Sound effect" }, { value: "ambience", label: "Ambience" }, { value: "transition", label: "Transition" }, { value: "lut", label: "Color table" }];
const LICENSES: Record<string, { url: string; commercial: boolean; redistribution: boolean }> = {
  "CC0-1.0": { url: "https://creativecommons.org/publicdomain/zero/1.0/", commercial: true, redistribution: true },
  "CC-BY-4.0": { url: "https://creativecommons.org/licenses/by/4.0/", commercial: true, redistribution: true },
  "CC-BY-NC-4.0": { url: "https://creativecommons.org/licenses/by-nc/4.0/", commercial: false, redistribution: true },
  "Own terms": { url: "", commercial: false, redistribution: false },
};
const slug = (s: string) => s.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 60) || "pack";
function Build({ onClose }: { onClose: () => void }) {
  const [about, setAbout] = useState({ name: "", description: "", author: "", version: "1.0.0", source: "", attribution: "" });
  const [license, setLicense] = useState("CC0-1.0");
  const [list, setList] = useState<Entry[]>([]);
  const [mine, setMine] = useState(false);
  const [busy, setBusy] = useState(false);
  const set = (k: keyof typeof about) => (e: React.ChangeEvent<HTMLInputElement>) => setAbout({ ...about, [k]: e.target.value });
  const put = (i: number, v: Partial<Entry>) => setList(list.map((x, j) => (j === i ? { ...x, ...v } : x)));
  const choose = () => attempt(async () => {
    const f = await pickFiles("Choose files", [{ name: "Sound and color tables", extensions: ["ogg", "wav", "mp3", "flac", "m4a", "cube"] }], true);
    setList((l) => [...l, ...f.filter((p) => !l.some((x) => x.path === p)).map((path) => ({ path, name: fileName(path).replace(/\.[^.]+$/, ""), kind: extension(path) === "cube" ? "lut" : "sfx", category: "Own" }))]);
  });
  // A color table is a file of its own and is not part of a preset.
  const presets = usePresets((s) => s.list).filter((p) => p.kind !== "export" && !p.pack && !p.body.grade?.lut && !list.some((x) => x.path === p.id));
  const missing = !about.name.trim() || !about.author.trim() || !about.source.trim() || !list.length || (license === "CC-BY-4.0" && !about.attribution.trim());
  const save = () => attempt(async () => {
    const path = await pickSave("Save the pack", `${safeName(about.name)}.bakupack`, PACK);
    if (!path) return;
    setBusy(true);
    try {
      const id = slug(about.name);
      const names = new Set<string>();
      const assets = list.map((x) => {
        let s = `${id}-${slug(x.name)}`.slice(0, 74);
        while (names.has(s)) s += "-2";
        names.add(s);
        return { id: s, name: x.name, kind: x.kind, category: x.category || "Own", file: `${x.kind}/${s}.${x.kind === "preset" ? "json" : extension(x.path)}`, author: about.author, source: about.source, license: { id: license, ...LICENSES[license], attribution: about.attribution } };
      });
      const n = await job<number>("packBuild", { pack: { id, name: about.name, version: about.version, description: about.description, author: about.author, assets }, files: list.map((x) => x.path), path });
      toast(`Built ${about.name} with ${plural(n, "asset")}.`, "ok");
      onClose();
    } finally {
      setBusy(false);
    }
  });
  return (
    <Dialog open size="lg" onClose={onClose} title="Build an asset pack" description="One file with your sounds, color tables and presets, their license and checksums. Others can install it." footer={<><Button onClick={onClose}>Cancel</Button><Button variant="primary" disabled={missing || !mine} busy={busy} onClick={save}>Build…</Button></>}>
      <div className="grid grid-cols-2 gap-2.5">
        <Field label="Name"><Input value={about.name} onChange={set("name")} /></Field>
        <Field label="Version"><Input value={about.version} onChange={set("version")} /></Field>
        <Field label="Description" className="col-span-2"><Input value={about.description} onChange={set("description")} /></Field>
        <Field label="Author"><Input value={about.author} onChange={set("author")} /></Field>
        <Field label="Source" hint="Who made the files, and how"><Input value={about.source} onChange={set("source")} /></Field>
        <div className="flex flex-col gap-1"><span className="text-xs font-medium text-muted">License</span><Select label="License" value={license} onChange={setLicense} options={Object.keys(LICENSES).map((x) => ({ value: x, label: x }))} /></div>
        <Field label="Credit" hint="Text that users of the files must show"><Input value={about.attribution} onChange={set("attribution")} /></Field>
      </div>
      <div className="mt-4 mb-1.5 flex items-center justify-between"><h3 className="font-medium">Files</h3><div className="flex gap-1.5"><Menu trigger={<Button size="sm" disabled={!presets.length}>Add a preset</Button>} items={presets.map((p) => ({ label: p.name, onSelect: () => setList((l) => [...l, { path: p.id, name: p.name, kind: "preset", category: "Own" }]) }))} /><Button size="sm" onClick={choose}>Add files…</Button></div></div>
      <ul className="flex flex-col gap-1.5">
        {list.map((x, i) => (
          <li key={x.path} className="flex gap-1.5">
            <Input aria-label="Name" value={x.name} onChange={(e) => put(i, { name: e.target.value })} title={x.kind === "preset" ? x.name : x.path} />
            {x.kind === "lut" || x.kind === "preset" ? <span className="w-36 shrink-0 self-center text-muted">{x.kind === "lut" ? "Color table" : "Preset"}</span> : <Select className="w-36 shrink-0" label="Kind" value={x.kind} onChange={(kind) => put(i, { kind })} options={KINDS.slice(0, 4)} />}
            <Input aria-label="Genre" className="w-32" value={x.category} onChange={(e) => put(i, { category: e.target.value })} />
            <IconButton label={`Remove ${x.name}`} onClick={() => setList(list.filter((_, j) => j !== i))}><Trash2 /></IconButton>
          </li>
        ))}
      </ul>
      <Checkbox className="mt-4" checked={mine} onCheckedChange={(v) => setMine(v === true)}>I may pass on these files under this license.</Checkbox>
    </Dialog>
  );
}
