import { useState } from "react";
import { clipTime } from "@/animations/evaluate";
import { Button, Checkbox, Select } from "@/components/ui";
import { Group, Line, Plain, useFocus, Value } from "@/features/inspector/controls";
import { clock, seconds, ticks } from "@/lib/time";
import { cutToBeats, findBeats, findSilence, normalize, removeSilence, type Silence } from "@/lib/tools";
import { clamp, plural } from "@/lib/utils";
import { change, edit, here, useProject } from "@/stores/project";
import { seek } from "@/stores/player";
import { attempt, toast } from "@/stores/toasts";
import * as ops from "@/timeline/ops";
import type { AudioProps, Project } from "@/types/project";

const BANDS = ["Low, 110 Hz", "Low mids, 500 Hz", "High mids, 2.5 kHz", "High, 8 kHz"];
const TONES: { name: string; eq: AudioProps["eq"] }[] = [{ name: "Flat", eq: [0, 0, 0, 0] }, { name: "Clear voice", eq: [-4, -2, 3, 2] }, { name: "Warm", eq: [3, 1, -1, -2] }, { name: "Bass", eq: [6, 0, 0, 0] }, { name: "Bright", eq: [0, 0, 2, 5] }, { name: "Telephone", eq: [-18, 4, 4, -18] }];
const LEVELS = [{ value: "-14", label: "−14 LUFS, music and most platforms" }, { value: "-16", label: "−16 LUFS, podcasts" }, { value: "-23", label: "−23 LUFS, television" }];
export function SoundTab() {
  const { clip, media, project, track } = useFocus();
  const seq = useProject((s) => s.seq);
  const ids = useProject((s) => s.selection);
  const a = clip.audio;
  const [busy, setBusy] = useState<string | null>(null);
  const [level, setLevel] = useState("-16");
  const set = (label: string, v: Partial<AudioProps>, merge?: string) => change(label, (c) => void Object.assign(c.audio, v), merge && `audio ${merge}`);
  const run = (name: string, f: () => Promise<unknown>) => (setBusy(name), attempt(() => f().finally(() => setBusy(null))));
  const s = ops.sequence(project, seq);
  const prev = ops.before(s, clip.id);
  const long = seconds(clip.duration);
  const fades = { min: 0, max: Math.max(0.5, Math.min(10, long)), step: 0.05, digits: 2, unit: "s", neutral: 0, hard: [0, long] as [number, number] };
  const pictures = s.tracks.filter((t) => t.kind !== "audio" && t.clips.length > 1);
  return (
    <>
      <Group title="Level">
        <Checkbox checked={a.muted} onCheckedChange={(v) => set("Mute", { muted: v === true })}>Mute</Checkbox>
        <Value path="volume" scale={{ min: 0, max: 2, step: 0.01, neutral: 1, by: 100, unit: "%", hard: [0, 4] }} />
        <Value path="gainDb" scale={{ min: -30, max: 30, step: 0.5, neutral: 0, unit: "dB", digits: 1 }} />
        <Value path="pan" scale={{ min: -1, max: 1, step: 0.02, neutral: 0, by: 100 }} />
        <Plain label="Fade in" value={seconds(a.fadeIn)} scale={fades} onChange={(v) => set("Fade in", { fadeIn: ticks(v) }, "in")} />
        <Plain label="Fade out" value={seconds(a.fadeOut)} scale={fades} onChange={(v) => set("Fade out", { fadeOut: ticks(v) }, "out")} />
        {prev && track.kind === "audio" && (
          <Plain label="Crossfade" value={clip.transitionIn ? seconds(clip.transitionIn.duration) : 0} scale={{ min: 0, max: Math.min(5, seconds(ops.maxTransition(s, clip.id, "in"))), step: 0.05, digits: 2, unit: "s", neutral: 0 }} onChange={(v) => edit("Crossfade", (p, q) => ops.setTransition(p, q, clip.id, "in", v > 0 ? { kind: "crossDissolve", duration: ticks(v), ease: "linear", params: {} } : undefined), { merge: "crossfade" })} />
        )}
        <div className="flex gap-1.5">
          <Select label="Loudness" className="min-w-0 flex-1" value={level} onChange={setLevel} options={LEVELS} />
          <Button busy={busy === "level"} disabled={!media} onClick={() => run("level", () => normalize(ids, Number(level)))}>Normalize</Button>
        </div>
      </Group>
      <Group title="Voice">
        <Plain label="Less noise" value={a.denoise} scale={{ min: 0, max: 1, step: 0.05, neutral: 0, by: 100, unit: "%" }} onChange={(denoise) => set("Noise reduction", { denoise }, "denoise")} />
        <Checkbox checked={a.voice} onCheckedChange={(v) => set("Clearer voice", { voice: v === true })}>Make speech clearer</Checkbox>
      </Group>
      <Group title="Equalizer" open={a.eq.some((v) => v !== 0)}>
        {BANDS.map((b, i) => <Plain key={b} label={b} value={a.eq[i]!} scale={{ min: -18, max: 18, step: 0.5, neutral: 0, unit: "dB", digits: 1 }} onChange={(v) => set("Equalizer", { eq: a.eq.map((x, j) => (j === i ? v : x)) as AudioProps["eq"] }, `eq ${i}`)} />)}
        <div className="flex flex-wrap gap-1">{TONES.map((t) => <Button key={t.name} size="sm" onClick={() => set("Equalizer", { eq: t.eq })}>{t.name}</Button>)}</div>
      </Group>
      <Group title="Dynamics and pitch" open={a.compress > 0 || a.limit || a.pitch !== 0}>
        <Plain label="Compress" value={a.compress} scale={{ min: 0, max: 1, step: 0.05, neutral: 0, by: 100, unit: "%" }} onChange={(compress) => set("Compressor", { compress }, "compress")} />
        <Checkbox checked={a.limit} onCheckedChange={(v) => set("Limiter", { limit: v === true })}>Limit the peaks</Checkbox>
        <Plain label="Pitch" value={a.pitch} scale={{ min: -12, max: 12, step: 0.5, neutral: 0, unit: "st", digits: 1, hard: [-24, 24] }} onChange={(pitch) => set("Pitch", { pitch }, "pitch")} />
      </Group>
      {media && (
        <Group title="Beats" open={!!media.beats?.length || media.kind === "audio"}>
          <div className="flex items-center gap-1.5">
            <Button size="sm" busy={busy === "beats"} onClick={() => run("beats", () => findBeats(media))}>{media.beats ? "Find the beats again" : "Find the beats"}</Button>
            {media.beats && <span className="text-xs text-faint">{plural(media.beats.length, "beat")}</span>}
          </div>
          {!!media.beats?.length && (
            <>
              {pictures.map((t) => <Button key={t.id} size="sm" disabled={t.locked} onClick={() => cutToBeats(t.id)}>Move the cuts of “{t.name}” to the beat</Button>)}
              <Button size="sm" onClick={() => markers(clip.id)}>Set a marker on every fourth beat</Button>
              <p className="text-xs text-faint">Beats show in the clip, and dragged clips snap to them.</p>
            </>
          )}
        </Group>
      )}
      {media && <Quiet />}
      <Duck />
    </>
  );
}
function markers(id: string): void {
  const { p, seq, s } = here();
  const c = ops.findClip(s, id)?.clip;
  if (!c) return;
  const beats = beatsOf(p, seq, id).filter((_, i) => i % 4 === 0);
  edit("Markers on beats", (x) => beats.reduce((q, t) => ops.setMarker(q, seq, { id: `b${t}`, time: t, label: "", color: "#eab308" }), x));
}
function beatsOf(p: Project, seq: string, id: string): number[] {
  const c = ops.findClip(ops.sequence(p, seq), id)!.clip;
  return (ops.mediaOf(p, c)?.beats ?? []).flatMap((b) => {
    const t = clipTime(c, b);
    return t === undefined ? [] : [c.start + t];
  });
}

function Quiet() {
  const { clip, media } = useFocus();
  const [db, setDb] = useState(-38);
  const [min, setMin] = useState(0.6);
  const [pad, setPad] = useState(0.12);
  const [found, setFound] = useState<{ clip: typeof clip; s: Silence } | null>(null);
  const [busy, setBusy] = useState(false);
  const fresh = found?.clip === clip ? found.s : null;
  const find = () => {
    setBusy(true);
    attempt(async () => {
      try {
        const s = await findSilence(clip.id, db, min, pad);
        setFound({ clip, s });
        if (!s.spans.length) toast("No pauses were found with these settings.");
      } finally {
        setBusy(false);
      }
    });
  };
  return (
    <Group title="Remove pauses" open={false}>
      <Plain label="Quieter than" value={db} scale={{ min: -70, max: -15, step: 1, neutral: -38, unit: "dB" }} onChange={setDb} />
      <Plain label="Longer than" value={min} scale={{ min: 0.1, max: 5, step: 0.1, neutral: 0.6, unit: "s", digits: 1 }} onChange={setMin} />
      <Plain label="Room" value={pad} scale={{ min: 0, max: 0.5, step: 0.01, neutral: 0.12, unit: "s", digits: 2 }} onChange={setPad} />
      <Button size="sm" busy={busy} disabled={!media} onClick={find}>Find the pauses</Button>
      {!!fresh?.spans.length && (
        <>
          <p>{plural(fresh.spans.length, "pause")}, {seconds(fresh.total).toFixed(1)} s in all.</p>
          <ul className="max-h-32 overflow-y-auto rounded border">{fresh.spans.map((x) => <li key={x.start}><button type="button" className="flex w-full justify-between px-2 py-0.5 text-xs hover:bg-raised" onClick={() => seek(x.start)}><span className="tabular-nums">{clock(seconds(x.start), 1)}</span><span className="text-faint">{seconds(x.end - x.start).toFixed(1)} s</span></button></li>)}</ul>
          <Button size="sm" variant="primary" onClick={() => removeSilence(fresh) && toast(`The timeline is ${seconds(fresh.total).toFixed(1)} s shorter.`, "ok")}>Remove them from all tracks</Button>
        </>
      )}
    </Group>
  );
}
/** Lowers this track while another one speaks. */
export function Duck() {
  const { project, track } = useFocus();
  const seq = useProject((s) => s.seq);
  const others = ops.sequence(project, seq).tracks.filter((t) => t.id !== track.id && t.kind !== "text" && t.kind !== "caption" && t.kind !== "adjustment");
  const d = track.duck;
  const set = (v: Partial<NonNullable<typeof d>> | null, merge?: string) => edit("Ducking", (p, q) => ops.setTrack(p, q, track.id, { duck: v ? { source: others[0]?.id ?? "", thresholdDb: -35, amountDb: 12, attack: 0.08, release: 0.4, ...d, ...v } : undefined }), { merge });
  return (
    <Group title="Quieter while someone speaks" open={!!d}>
      <Line label="Listens to"><Select label="Track to listen to" className="min-w-0 flex-1" value={d?.source ?? ""} onChange={(v) => set(v ? { source: v } : null)} options={[{ value: "", label: "Off" }, ...others.map((t) => ({ value: t.id, label: t.name }))]} /></Line>
      {d && (
        <>
          <Plain label="Lower by" value={d.amountDb} scale={{ min: 0, max: 40, step: 1, neutral: 12, unit: "dB" }} onChange={(v) => set({ amountDb: clamp(v, 0, 60) }, "duck a")} />
          <Plain label="Threshold" value={d.thresholdDb} scale={{ min: -60, max: 0, step: 1, neutral: -35, unit: "dB" }} onChange={(thresholdDb) => set({ thresholdDb }, "duck t")} />
        </>
      )}
      <p className="text-xs text-faint">This is a setting of the whole track “{track.name}”.</p>
    </Group>
  );
}
