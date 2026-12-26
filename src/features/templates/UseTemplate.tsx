import { Check, FileVideo, Music, Upload, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Button, Checkbox, Dialog, Field, IconButton, Input, Select, Textarea } from "@/components/ui";
import { MediaPicture } from "@/features/browser/MediaPanel";
import { call } from "@/lib/engine";
import type { Info } from "@/lib/document";
import { cover, useLoaded } from "@/lib/media";
import { pickFiles } from "@/lib/platform";
import { getTemplate, fieldsOf, slotsOf, start, suggestions, type Template } from "@/lib/templates";
import { clock, seconds } from "@/lib/time";
import { cn, plural } from "@/lib/utils";
import { audition, downloadAsset, hush, useLibrary } from "@/stores/library";
import { attempt, report, toast } from "@/stores/toasts";
import { show, useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Media } from "@/types/project";

const PACES = [{ value: "0.7", label: "Faster (70 %)" }, { value: "0.85", label: "A little faster (85 %)" }, { value: "1", label: "As designed" }, { value: "1.25", label: "Slower (125 %)" }, { value: "1.6", label: "Much slower (160 %)" }];

/** Fills a template: media for its slots, words for its texts, music, size and pace. */
export function UseTemplate() {
  const id = useUi((s) => s.subject);
  const [t, setT] = useState<Template | null>(null);
  useEffect(() => {
    getTemplate(id).then(setT, (e: unknown) => (report(e), show(null)));
  }, [id]);
  return t && <Fill key={t.id} t={t} />;
}
const close = () => (hush(), show(null));
function Fill({ t }: { t: Template }) {
  const slots = useMemo(() => slotsOf(t.project), [t]);
  const fields = useMemo(() => fieldsOf(t.project), [t]);
  const pictures = slots.filter((m) => m.kind !== "audio");
  const [files, setFiles] = useState<Record<string, Media>>({});
  const [texts, setTexts] = useState<Record<string, string>>({});
  const [name, setName] = useState(t.name);
  const [size, setSize] = useState("own");
  const [pace, setPace] = useState("1");
  const [beats, setBeats] = useState(false);
  const [busy, setBusy] = useState(false);
  const { value } = useLoaded(cover, t.id, t.id);
  const s = t.project.settings;
  const sizes: Record<string, [number, number]> = { own: [s.width, s.height], "16:9": [1920, 1080], "9:16": [1080, 1920], "1:1": [1080, 1080], "4:5": [1080, 1350] };
  const length = ops.lengthOf(ops.sequence(t.project, t.project.root)) * Number(pace);
  const read = async (multiple: boolean, sound = false) => {
    const f = (await call<Info>("info")).formats;
    const paths = await pickFiles(sound ? "Choose music" : multiple ? "Choose files for the template" : "Choose a file", [{ name: "Media", extensions: sound ? f.audio : [...f.video, ...f.image] }], multiple);
    const got = await call<{ path: string; media?: Media; error?: string }[]>("import", { paths });
    const bad = got.find((x) => x.error);
    if (bad) toast(`${bad.path}: ${bad.error}`, "bad");
    return got.flatMap((x) => (x.media ? [x.media] : []));
  };
  const choose = (slot: Media) => attempt(async () => {
    const [m] = await read(false, slot.kind === "audio");
    if (m) setFiles((x) => ({ ...x, [slot.id]: m }));
  });
  const chooseMany = () => attempt(async () => {
    const got = await read(true);
    setFiles((x) => {
      const out = { ...x };
      const free = pictures.filter((p) => !out[p.id]);
      got.forEach((m, i) => free[i] && (out[free[i].id] = m));
      return out;
    });
    if (got.length > pictures.length) toast(`The template has ${plural(pictures.length, "place")}. The other files were left out.`);
  });
  const make = () => {
    setBusy(true);
    hush();
    start(t, { name, slots: files, texts, size: sizes[size]!, pace: Number(pace), beats }).catch(report).finally(() => setBusy(false));
  };
  const left = pictures.filter((p) => !files[p.id]).length;
  return (
    <Dialog
      open
      size="xl"
      onClose={close}
      title={t.name}
      description={`${t.description} By ${t.author}, version ${t.version}, ${t.license}.`}
      footer={
        <>
          <span className="mr-auto self-center text-xs text-muted">{left ? `${plural(left, "place")} still empty. You can fill them later in the timeline.` : "Everything is filled."}</span>
          <Button onClick={close}>Cancel</Button>
          <Button variant="primary" busy={busy} onClick={make}>Create the project</Button>
        </>
      }
    >
      <div className="grid grid-cols-[minmax(0,1fr)_15rem] gap-5">
        <div className="flex min-w-0 flex-col gap-4">
          {pictures.length > 0 && (
            <section>
              <div className="mb-2 flex items-center justify-between"><h3 className="font-medium">Media</h3><Button size="sm" onClick={chooseMany}><Upload />Choose several files</Button></div>
              <div className="grid grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-2">
                {pictures.map((p, i) => {
                  const m = files[p.id];
                  return (
                    <div key={p.id} className="relative">
                      <button type="button" onClick={() => choose(p)} className="w-full overflow-hidden rounded border text-left hover:border-strong">
                        <div className="relative flex aspect-video items-center justify-center bg-raised">{m ? <MediaPicture media={m} /> : <FileVideo className="size-5 text-faint" aria-hidden />}</div>
                        <div className="px-1.5 py-1 text-xs"><div className="truncate" title={p.placeholder}>{i + 1}. {p.placeholder}</div><div className="truncate text-faint">{m ? m.name : `Needs ${slotLength(t, p.id)}`}</div></div>
                      </button>
                      {m && <IconButton label={`Empty ${p.placeholder}`} size="tiny" className="absolute top-1 right-1 bg-black/60 text-white" onClick={() => setFiles(({ [p.id]: _, ...x }) => x)}><X /></IconButton>}
                    </div>
                  );
                })}
              </div>
            </section>
          )}
          {fields.length > 0 && (
            <section>
              <h3 className="mb-2 font-medium">Texts</h3>
              <div className="grid grid-cols-2 gap-2">
                {fields.map((c) => (
                  <Field key={c.id} label={c.field!}>
                    {c.text!.content.includes("\n") ? <Textarea className="min-h-14" value={texts[c.id] ?? c.text!.content} onChange={(e) => setTexts({ ...texts, [c.id]: e.target.value })} /> : <Input value={texts[c.id] ?? c.text!.content} onChange={(e) => setTexts({ ...texts, [c.id]: e.target.value })} />}
                  </Field>
                ))}
              </div>
            </section>
          )}
          {slots.filter((m) => m.kind === "audio").map((m) => <Music1 key={m.id} t={t} slot={m} value={files[m.id]} onFile={() => choose(m)} onChange={(v) => setFiles((x) => (v ? { ...x, [m.id]: v } : Object.fromEntries(Object.entries(x).filter(([k]) => k !== m.id))))} beats={beats} onBeats={setBeats} />)}
        </div>
        <div className="flex flex-col gap-3">
          {value && <img src={value} alt="" className="max-h-60 w-full rounded border object-contain" />}
          <Field label="Name of the project"><Input value={name} onChange={(e) => setName(e.target.value)} /></Field>
          <div className="flex flex-col gap-1"><span className="text-xs font-medium text-muted">Size</span>
            <Select label="Size" value={size} onChange={setSize} options={Object.entries(sizes).map(([k, [w, h]]) => ({ value: k, label: k === "own" ? `As designed (${w} × ${h})` : `${k} (${w} × ${h})` }))} />
            {size !== "own" && <span className="text-xs text-faint">Texts and shapes keep their relative places. Check them afterwards.</span>}
          </div>
          <div className="flex flex-col gap-1"><span className="text-xs font-medium text-muted">Pace</span><Select label="Pace" value={pace} onChange={setPace} options={PACES} /></div>
          <p className="text-xs text-muted">{clock(seconds(length), 1)} long. All parts stay editable afterwards.</p>
        </div>
      </div>
    </Dialog>
  );
}
function slotLength(t: Template, slot: string): string {
  const all = t.project.sequences.flatMap((s) => s.tracks.flatMap((k) => k.clips.filter((c) => c.media === slot)));
  return `${seconds(Math.max(0, ...all.map((c) => c.duration))).toFixed(1)} s`;
}
function Music1({ t, slot, value, onFile, onChange, beats, onBeats }: { t: Template; slot: Media; value?: Media; onFile: () => void; onChange: (m?: Media) => void; beats: boolean; onBeats: (v: boolean) => void }) {
  const assets = useLibrary((s) => s.assets);
  const playing = useLibrary((s) => s.playing?.id);
  const list = useMemo(() => suggestions(assets, t.audio), [assets, t]);
  const take = (id: string) => attempt(async () => {
    const a = useLibrary.getState().assets.find((x) => x.id === id);
    if (!a || (!a.path && !(await downloadAsset(a)))) return;
    onChange(await call<Media>("libraryMedia", { id }));
  });
  return (
    <section>
      <div className="mb-2 flex items-center justify-between"><h3 className="font-medium">{slot.placeholder}</h3><Button size="sm" onClick={onFile}><Upload />Choose a file</Button></div>
      <ul className="grid grid-cols-2 gap-1.5">
        {value && !list.some((a) => a.id === value.asset?.id) && <li className="flex items-center gap-2 rounded border border-accent px-2 py-1"><Music className="size-3.5" /><span className="min-w-0 flex-1 truncate">{value.name}</span><IconButton label="Remove" size="tiny" onClick={() => onChange()}><X /></IconButton></li>}
        {list.map((a) => {
          const on = value?.asset?.id === a.id;
          return (
            <li key={a.id} className={cn("flex items-center gap-2 rounded border px-2 py-1", on && "border-accent")}>
              <Button variant="ghost" size="tiny" aria-label={playing === a.id ? `Stop ${a.name}` : `Listen to ${a.name}`} onClick={() => (playing === a.id ? hush() : void audition(a.id, a.path))}>{playing === a.id ? "■" : "▶"}</Button>
              <button type="button" className="min-w-0 flex-1 text-left" aria-pressed={on} onClick={() => (on ? onChange() : take(a.id))}>
                <span className="block truncate">{a.name}</span>
                <span className="block truncate text-xs text-faint">{a.category}{a.bpm ? `, ${Math.round(a.bpm)} BPM` : ""}{a.path ? "" : ", download"}</span>
              </button>
              {on && <Check className="size-3.5 text-accent" aria-hidden />}
            </li>
          );
        })}
      </ul>
      {value && <Checkbox className="mt-2" checked={beats} onCheckedChange={(v) => onBeats(v === true)}>Move the cuts to the beat of the music</Checkbox>}
    </section>
  );
}
