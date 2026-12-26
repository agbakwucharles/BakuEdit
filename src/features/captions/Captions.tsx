import { Captions as Icon, Download, FolderInput, Merge, Plus, Scissors, Trash2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Button, IconButton, Select } from "@/components/ui";
import { matches, Nothing, SearchBox } from "@/features/browser/parts";
import { addCaptions, exportCaptions, importCaptions } from "@/lib/document";
import { call } from "@/lib/engine";
import { clock, SECOND, seconds } from "@/lib/time";
import { transcribe } from "@/lib/tools";
import { cn } from "@/lib/utils";
import { seek, usePlayer } from "@/stores/player";
import { edit, select, useProject } from "@/stores/project";
import { setSettings, useSettings } from "@/stores/settings";
import { attempt, toast } from "@/stores/toasts";
import { openSettings } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import type { Clip, TextStyle } from "@/types/project";

export interface Model { model: { id: string; name: string; purpose: string; size: number; license: string; source: string; memory: number; note: string }; installed: boolean }
export const LANGUAGES = [["auto", "Detect the language"], ["en", "English"], ["de", "German"], ["fr", "French"], ["es", "Spanish"], ["it", "Italian"], ["pt", "Portuguese"], ["nl", "Dutch"], ["pl", "Polish"], ["sv", "Swedish"], ["tr", "Turkish"], ["ru", "Russian"], ["uk", "Ukrainian"], ["ar", "Arabic"], ["he", "Hebrew"], ["hi", "Hindi"], ["id", "Indonesian"], ["vi", "Vietnamese"], ["ja", "Japanese"], ["ko", "Korean"], ["zh", "Chinese"], ["yo", "Yoruba"], ["ha", "Hausa"], ["sw", "Swahili"]].map(([value, label]) => ({ value: value!, label: label! }));

/** Changes the words and keeps their times where the count still fits. */
function setWords(c: Clip, content: string): void {
  if (!c.text) return;
  const before = c.text.words;
  c.text.content = content;
  c.name = content.split("\n")[0]!.slice(0, 40);
  const n = content.split(/\s+/).filter(Boolean).length;
  if (!before?.length || before.length === n) return;
  // The number of words changed, so they are spread evenly again.
  c.text.words = Array.from({ length: n }, (_, i) => Math.round((c.duration * i) / n));
}
const STYLES: { name: string; style: Partial<TextStyle> }[] = [
  { name: "Outline", style: { outline: 0.07, outlineColor: "#000000", background: undefined, highlight: undefined, highlightBackground: undefined } },
  { name: "Box", style: { outline: 0, background: "#000000b8", highlight: undefined, highlightBackground: undefined } },
  { name: "Words in red", style: { outline: 0.07, outlineColor: "#000000", background: undefined, highlight: "#ff4a4a", highlightBackground: undefined } },
  { name: "Words with a box", style: { outline: 0.05, outlineColor: "#000000", background: undefined, highlight: "#ffffff", highlightBackground: "#ef2f2f" } },
];
export function CaptionsPanel() {
  const { project, seq, selection } = useProject((s) => s);
  const time = usePlayer((s) => s.time);
  const { captionLanguage, captionModel } = useSettings();
  const [q, setQ] = useState("");
  const [models, setModels] = useState<Model[]>([]);
  const [busy, setBusy] = useState(false);
  const [whisper, setWhisper] = useState<string | null | undefined>();
  useEffect(() => {
    void Promise.all([call<Model[]>("models"), call<{ whisper: string | null }>("info")]).then(([m, i]) => (setModels(m), setWhisper(i.whisper)), () => setWhisper(null));
  }, []);
  const tracks = useMemo(() => (project ? ops.sequence(project, seq).tracks.filter((t) => t.kind === "caption") : []), [project, seq]);
  const all = useMemo(() => tracks.flatMap((t) => t.clips).filter((c) => c.text).sort((a, b) => a.start - b.start), [tracks]);
  const shown = all.filter((c) => matches(q, c.text!.content));
  const here = all.find((c) => time >= c.start && time < ops.end(c))?.id;
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => {
    if (here) list.current?.querySelector(`[data-cue="${here}"]`)?.scrollIntoView({ block: "nearest" });
  }, [here]);
  const installed = models.filter((m) => m.model.purpose === "captions" && m.installed);
  const ready = whisper && installed.length > 0;
  const model = installed.some((m) => m.model.id === captionModel) ? captionModel : (installed[0]?.model.id ?? "");
  const run = () => {
    if (model !== captionModel) void setSettings({ captionModel: model });
    setBusy(true);
    attempt(() => transcribe(selection.length ? selection : undefined).finally(() => setBusy(false)));
  };
  const style = (s: Partial<TextStyle>) => edit("Caption style", (p, id) => ops.update(p, id, all.map((c) => c.id), (c) => {
    for (const [k, v] of Object.entries(s)) if (v === undefined) delete c.text![k as "background"]; else Object.assign(c.text!, { [k]: v });
  }));
  const splitAt = (c: Clip) => {
    const words = c.text!.content.split(/\s+/).filter(Boolean);
    if (words.length < 2) return toast("One word cannot be split.", "warn");
    const k = Math.ceil(words.length / 2);
    const cut = c.start + (c.text!.words?.[k] ?? Math.round((c.duration * k) / words.length));
    edit("Split caption", (p, id) => {
      const q = ops.split(p, id, [c.id], cut);
      const t = ops.sequence(q, id).tracks.find((x) => x.clips.some((y) => y.id === c.id))!;
      const next = t.clips[t.clips.findIndex((x) => x.id === c.id) + 1];
      if (!next || q === p) return p;
      const times = c.text!.words;
      const a = ops.update(q, id, [c.id], (x) => { x.text!.content = words.slice(0, k).join(" "); if (times) x.text!.words = times.slice(0, k); });
      return ops.update(a, id, [next.id], (x) => { x.text!.content = words.slice(k).join(" "); if (times) x.text!.words = times.slice(k).map((w) => Math.max(0, w - (cut - c.start))); });
    });
  };
  const join = (c: Clip) => edit("Join captions", (p, id) => {
    const t = ops.sequence(p, id).tracks.find((x) => x.clips.some((y) => y.id === c.id))!;
    const next = t.clips[t.clips.findIndex((x) => x.id === c.id) + 1];
    if (!next?.text) return p;
    const q = ops.remove(p, id, [next.id]);
    return ops.update(q, id, [c.id], (x) => {
      const n = x.text!.content.split(/\s+/).filter(Boolean).length;
      const mine = x.text!.words ?? Array.from({ length: n }, (_, i) => Math.round((c.duration * i) / n));
      const theirs = next.text!.words ?? [0];
      x.duration = ops.end(next) - x.start;
      x.text!.content = `${x.text!.content} ${next.text!.content}`;
      x.text!.words = [...mine, ...theirs.map((w) => w + next.start - x.start)];
    });
  });
  const addOne = () => {
    const at = usePlayer.getState().time;
    const track = tracks.find((t) => ops.isFree(t, at, at + 1));
    if (!track) return addCaptions([{ start: at, end: at + 2 * SECOND, text: "New caption", words: [] }], "Add a caption");
    const next = track.clips.find((c) => c.start > at)?.start ?? Infinity;
    const model = all[0]?.text;
    edit("Add a caption", (p, id) => ops.add(p, id, [ops.newClip("caption", "New caption", Math.min(2 * SECOND, next - at), { text: { ...(model ?? ops.captionStyle("", p.settings.height > p.settings.width)), content: "New caption", words: undefined }, transform: { ...(all[0]?.transform ?? { ...ops.newClip("caption", "", 1).transform, y: 0.36 }) } })], at, track.id));
  };
  return (
    <>
      <div className="flex shrink-0 flex-col gap-1.5 border-b p-2">
        {whisper !== undefined && !ready ? (
          <div className="rounded border bg-raised/50 p-2 text-xs text-muted">
            <p>Captions from speech are made on this computer. {!whisper ? "For that, the program whisper.cpp must be installed." : "For that, a speech model must be downloaded once."}</p>
            <Button size="sm" className="mt-1.5" onClick={() => openSettings("models")}>{whisper ? "Choose a model" : "How to set it up"}</Button>
          </div>
        ) : (
          <>
            <div className="grid grid-cols-2 gap-1.5">
              <Select label="Language" value={captionLanguage} onChange={(v) => void setSettings({ captionLanguage: v })} options={LANGUAGES} />
              <Select label="Speech model" value={model} onChange={(v) => void setSettings({ captionModel: v })} options={installed.map((m) => ({ value: m.model.id, label: m.model.name }))} />
            </div>
            <Button variant="primary" busy={busy} disabled={!ready} onClick={run}><Icon />{selection.length ? "Make captions for the selection" : "Make captions from speech"}</Button>
          </>
        )}
        <div className="flex gap-1.5">
          <Button size="sm" className="flex-1" onClick={() => attempt(() => importCaptions())}><FolderInput />Import</Button>
          <Button size="sm" className="flex-1" disabled={!all.length} onClick={() => attempt(exportCaptions)}><Download />Export</Button>
          <Button size="sm" className="flex-1" onClick={addOne}><Plus />Add</Button>
        </div>
      </div>
      {all.length > 0 && <SearchBox label="Search captions" value={q} onChange={setQ} />}
      {all.length > 0 && <div className="flex shrink-0 flex-wrap gap-1 border-b p-2" role="group" aria-label="Style of all captions">{STYLES.map((s) => <Button key={s.name} size="sm" onClick={() => style(s.style)}>{s.name}</Button>)}</div>}
      <ul ref={list} className="min-h-0 flex-1 overflow-y-auto">
        {shown.map((c) => (
          <li key={c.id} data-cue={c.id} className={cn("group border-b px-2 py-1.5", here === c.id && "bg-raised/60", selection.includes(c.id) && "shadow-[inset_2px_0_var(--accent)]")}>
            <div className="flex h-5.5 items-center">
              <button type="button" className="text-xs text-muted tabular-nums hover:text-foreground" onClick={() => (seek(c.start), select([c.id]))}>{clock(seconds(c.start), 1)} – {clock(seconds(ops.end(c)), 1)}</button>
              <span className="ml-auto flex opacity-0 group-focus-within:opacity-100 group-hover:opacity-100">
                <IconButton label="Split in the middle" size="tiny" onClick={() => splitAt(c)}><Scissors /></IconButton>
                <IconButton label="Join with the next" size="tiny" onClick={() => join(c)}><Merge /></IconButton>
                <IconButton label="Delete" size="tiny" onClick={() => edit("Delete caption", (p, id) => ops.remove(p, id, [c.id]))}><Trash2 /></IconButton>
              </span>
            </div>
            <textarea aria-label={`Caption at ${clock(seconds(c.start), 1)}`} rows={Math.min(3, Math.ceil(c.text!.content.length / 38) || 1)} value={c.text!.content} spellCheck onFocus={() => select([c.id])} onChange={(e) => edit("Caption", (p, id) => ops.update(p, id, [c.id], (x) => setWords(x, e.target.value)), { merge: `cue ${c.id}` })} className="w-full resize-none rounded border border-transparent bg-transparent px-1 hover:border-border focus:border-border focus:bg-background" />
          </li>
        ))}
        {!all.length && <Nothing>Import an SRT or VTT file, make captions from speech, or add them by hand.</Nothing>}
      </ul>
    </>
  );
}
