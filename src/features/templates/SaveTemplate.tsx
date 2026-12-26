import { useMemo, useState } from "react";
import { Button, Checkbox, Dialog, Field, Input, Select, Textarea } from "@/components/ui";
import { templatesChanged } from "@/features/templates/Templates";
import { bytes, call } from "@/lib/engine";
import { TEMPLATE } from "@/lib/document";
import { useLoaded } from "@/lib/media";
import { pickSave } from "@/lib/platform";
import { CATEGORIES, hintOf, type Template, toTemplate } from "@/lib/templates";
import { clock, seconds } from "@/lib/time";
import { message, safeName, uid } from "@/lib/utils";
import { usePlayer } from "@/stores/player";
import { useProject } from "@/stores/project";
import { toast } from "@/stores/toasts";
import { show } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Project } from "@/types/project";

const LICENSES = ["CC0-1.0", "CC-BY-4.0", "CC-BY-SA-4.0", "MIT", "Personal use"].map((x) => ({ value: x, label: x }));

export function SaveTemplate() {
  const { project, seq } = useProject((s) => s);
  return project && <Form p={project} seq={seq} />;
}
function Form({ p, seq }: { p: Project; seq: string }) {
  const [whole, setWhole] = useState(true);
  const root = whole ? p.root : seq;
  const s = ops.sequence(p, root);
  const [id] = useState(uid);
  const [about, setAbout] = useState({ name: p.name, description: "", category: "Other", tags: "", author: "", version: "1.0.0", license: "CC0-1.0" });
  const length = ops.lengthOf(s);
  const [poster, setPoster] = useState(Math.min(usePlayer.getState().time, Math.max(0, length - 1)));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { media, texts } = useMemo(() => {
    const q = ops.tidy({ ...p, root });
    const clips = q.sequences.flatMap((x) => x.tracks.flatMap((t) => t.clips));
    const used = new Set(clips.map((c) => c.media));
    return { media: p.media.filter((m) => used.has(m.id)), texts: clips.filter((c) => c.kind === "text" && c.text) };
  }, [p, root]);
  const [slots, setSlots] = useState<Record<string, string>>(() => Object.fromEntries(media.filter((m) => !m.asset || m.placeholder).map((m) => [m.id, m.placeholder ?? m.name.replace(/\.[^.]+$/, "")])));
  const [fields, setFields] = useState<Record<string, string>>(() => Object.fromEntries(texts.map((c, i) => [c.id, c.field ?? `Text ${i + 1}`])));
  const build = (): Template =>
    toTemplate(p, root, { id: `own-${id}`, ...about, tags: about.tags.split(",").map((x) => x.trim()).filter(Boolean), poster, audio: hintOf(media) }, slots, fields);
  const { value: picture } = useLoaded(still, { p, root, t: poster }, `${root}@${poster}`);
  const run = (f: (t: Template) => Promise<void>) => {
    setBusy(true);
    setError(null);
    f(build()).catch((e: unknown) => setError(message(e))).finally(() => setBusy(false));
  };
  const set = (k: keyof typeof about) => (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => setAbout({ ...about, [k]: e.target.value });
  const mark = (all: Record<string, string>, put: (v: Record<string, string>) => void, key: string, name: string) => (
    <div className="flex items-center gap-2">
      <Checkbox checked={all[key] !== undefined} aria-label={`${name} can be replaced`} onCheckedChange={(on) => put(on ? { ...all, [key]: name } : Object.fromEntries(Object.entries(all).filter(([k]) => k !== key)))} />
      <span className="w-40 truncate" title={name}>{name}</span>
      <Input className="flex-1" aria-label={`Label for ${name}`} disabled={all[key] === undefined} value={all[key] ?? "Stays as it is"} onChange={(e) => put({ ...all, [key]: e.target.value })} />
    </div>
  );
  return (
    <Dialog
      open
      size="xl"
      onClose={() => show(null)}
      title="Make a template"
      description="Others choose their own media and texts for the places that you mark. Everything else stays as you made it."
      footer={
        <>
          {error && <p role="alert" className="mr-auto self-center text-xs text-bad">{error}</p>}
          <Button busy={busy} onClick={() => run(async (t) => {
            const path = await pickSave("Export the template", `${safeName(t.name)}.bakutemplate`, TEMPLATE);
            if (!path) return;
            await call("templateExport", { template: t, path });
            toast(`Wrote ${t.name}.`, "ok");
          })}>Export a file…</Button>
          <Button variant="primary" busy={busy} onClick={() => run(async (t) => {
            await call("templateSave", { template: t });
            templatesChanged();
            show(null);
            toast(`Saved the template ${t.name}.`, "ok");
          })}>Save on this computer</Button>
        </>
      }
    >
      <div className="grid grid-cols-2 gap-5">
        <div className="flex flex-col gap-3">
          <Field label="Name"><Input value={about.name} onChange={set("name")} /></Field>
          <Field label="Description"><Textarea className="min-h-16" value={about.description} onChange={set("description")} /></Field>
          <div className="grid grid-cols-2 gap-2">
            <div className="flex flex-col gap-1"><span className="text-xs font-medium text-muted">Category</span><Select label="Category" value={about.category} onChange={(category) => setAbout({ ...about, category })} options={CATEGORIES.map((c) => ({ value: c, label: c }))} /></div>
            <Field label="Tags" hint="Separated by commas"><Input value={about.tags} onChange={set("tags")} /></Field>
            <Field label="Author" error={error && !about.author ? "Required" : null}><Input value={about.author} onChange={set("author")} /></Field>
            <Field label="Version"><Input value={about.version} onChange={set("version")} /></Field>
            <div className="flex flex-col gap-1"><span className="text-xs font-medium text-muted">License</span><Select label="License" value={about.license} onChange={(license) => setAbout({ ...about, license })} options={LICENSES} /></div>
          </div>
          {p.root !== seq && <Checkbox checked={!whole} onCheckedChange={(v) => setWhole(v !== true)}>Only the open sequence, “{s.name}”</Checkbox>}
          <div>
            <span className="text-xs font-medium text-muted">Thumbnail</span>
            <div className="mt-1 flex h-40 items-center justify-center rounded border bg-[#0b0b0c]">{picture && <img src={picture} alt="Thumbnail" className="max-h-full max-w-full" />}</div>
            <input type="range" aria-label="Moment of the thumbnail" className="mt-1 w-full accent-accent" min={0} max={Math.max(1, length - 1)} value={poster} onChange={(e) => setPoster(Number(e.target.value))} />
            <span className="text-xs text-faint">At {clock(seconds(poster), 1)}</span>
          </div>
        </div>
        <div className="flex min-w-0 flex-col gap-4">
          <section>
            <h3 className="mb-1.5 font-medium">Media that others replace</h3>
            <div className="flex flex-col gap-1.5">{media.map((m) => <div key={m.id}>{mark(slots, setSlots, m.id, m.name)}</div>)}{!media.length && <p className="text-xs text-faint">The timeline has no media.</p>}</div>
            {media.some((m) => slots[m.id] === undefined && !m.asset) && <p className="mt-1.5 text-xs text-warn">Files that stay are copied into the template. Only pass on files that you may share.</p>}
          </section>
          <section>
            <h3 className="mb-1.5 font-medium">Texts that others change</h3>
            <div className="flex flex-col gap-1.5">{texts.map((c) => <div key={c.id}>{mark(fields, setFields, c.id, c.text!.content.split("\n")[0]!.slice(0, 40))}</div>)}{!texts.length && <p className="text-xs text-faint">The timeline has no texts.</p>}</div>
          </section>
        </div>
      </div>
    </Dialog>
  );
}
const still = async ({ p, root, t }: { p: Project; root: string; t: number }): Promise<string> => {
  const k = 320 / Math.max(p.settings.width, p.settings.height);
  return URL.createObjectURL(new Blob([await bytes("sheet", { project: p, sequence: root, times: [t], width: Math.round(p.settings.width * k), height: Math.round(p.settings.height * k) })], { type: "image/png" }));
};
