import { Circle, Mic, Square } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button, Dialog, Select, Switch } from "@/components/ui";
import { call } from "@/lib/engine";
import { clock } from "@/lib/time";
import { importFiles, newProject } from "@/lib/document";
import { usePlayer, play, pause } from "@/stores/player";
import { edit, useProject } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { report, toast } from "@/stores/toasts";
import { show } from "@/stores/ui";
import * as ops from "@/timeline/ops";

interface Source { id: string; name: string }
interface Sources { screens: Source[]; cameras: Source[]; notes: string[] }
interface State { active: boolean; seconds: number; level: number; error: string | null }
const KINDS = [{ value: "", label: "Voice only" }, { value: "screen", label: "Screen" }, { value: "camera", label: "Camera" }];

/** Records the voice, the screen or a camera and puts the files into the project. */
export function Recorder() {
  const cfg = useSettings();
  const project = useProject((s) => s.project);
  const [sources, setSources] = useState<Sources | null>(null);
  const [inputs, setInputs] = useState<string[]>([]);
  const [kind, setKind] = useState("");
  const [source, setSource] = useState("");
  const [voice, setVoice] = useState(true);
  const [mic, setMic] = useState(cfg.inputDevice);
  const [fps, setFps] = useState("30");
  const [along, setAlong] = useState(false);
  const [state, setState] = useState<State | null>(null);
  const [count, setCount] = useState(0);
  const start = useRef(0);
  useEffect(() => {
    void call<{ inputs: string[] }>("devices").then((d) => setInputs(d.inputs), report);
  }, []);
  // Asking for the devices may make the system ask for permission, so it waits until it is needed.
  useEffect(() => {
    if (kind && !sources) call<Sources>("recordSources").then(setSources, (e: unknown) => (report(e), setSources({ screens: [], cameras: [], notes: [] })));
  }, [kind, sources]);
  const list = kind === "screen" ? sources?.screens : kind === "camera" ? sources?.cameras : [];
  const chosen = list?.some((s) => s.id === source) ? source : (list?.[0]?.id ?? "");
  const on = !!state?.active;
  useEffect(() => {
    if (!on) return;
    const t = setInterval(() => void call<State>("recordState").then((s) => {
      setState(s);
      if (!s.active && s.error) toast(s.error, "bad");
    }, report), 150);
    return () => clearInterval(t);
  }, [on]);
  const begin = async () => {
    try {
      for (let i = 3; i > 0; i--) {
        setCount(i);
        await new Promise((r) => setTimeout(r, 700));
      }
      setCount(0);
      start.current = usePlayer.getState().time;
      await call("recordStart", { kind, source: chosen, fps: Number(fps), microphone: voice || !kind ? mic : null });
      setState({ active: true, seconds: 0, level: 0, error: null });
      if (along && project) await play(1);
    } catch (e) {
      setCount(0);
      report(e);
    }
  };
  const stop = async () => {
    pause();
    try {
      const paths = await call<string[]>("recordStop");
      setState(null);
      if (!paths.length) return toast("Nothing was recorded.", "warn");
      if (!useProject.getState().project) newProject("Recording");
      const media = await importFiles(paths);
      edit("Add the recording", (p, seq) => {
        const at = project ? start.current : 0;
        // The picture and the voice began at the same moment.
        return media.reduce((q, m) => ops.add(q, seq, [ops.clipFromMedia(q, m)], at).project, p);
      });
      show(null);
      toast("The recording is in the timeline.", "ok");
    } catch (e) {
      setState(null);
      report(e);
    }
  };
  const close = () => (on ? toast("Stop the recording first.", "warn") : count ? undefined : show(null));
  return (
    <Dialog open onClose={close} title="Record" description="The files stay on this computer, in the data folder of BakuEdit." footer={on ? <Button variant="primary" onClick={() => void stop()}><Square />Stop and add to the timeline</Button> : <><Button onClick={close}>Close</Button><Button variant="primary" disabled={count > 0 || (kind !== "" && !chosen)} onClick={() => void begin()}><Circle />{count ? `In ${count}…` : "Record"}</Button></>}>
      {on ? (
        <div className="flex flex-col items-center gap-3 py-6">
          <p className="flex items-center gap-2 text-2xl tabular-nums" role="timer"><span className="size-3 animate-pulse rounded-full bg-accent" />{clock(state.seconds, 1)}</p>
          {(voice || !kind) && <div role="meter" aria-label="Level of the microphone" aria-valuenow={Math.round(state.level * 100)} aria-valuemin={0} aria-valuemax={100} className="h-2 w-60 overflow-hidden rounded bg-raised"><div className={state.level > 0.95 ? "h-full bg-bad" : "h-full bg-ok"} style={{ width: `${Math.min(1, Math.sqrt(state.level)) * 100}%` }} /></div>}
          {(voice || !kind) && state.seconds > 1.5 && state.level === 0 && <p className="text-center text-xs text-warn">The microphone is silent. Check that the system allows BakuEdit to use it.</p>}
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <Line label="What"><Select label="What" className="flex-1" value={kind} onChange={setKind} options={KINDS} /></Line>
          {kind && <Line label={kind === "screen" ? "Screen" : "Camera"}><Select label="Source" className="flex-1" value={chosen} onChange={setSource} options={(list ?? []).map((s) => ({ value: s.id, label: s.name }))} disabled={!list?.length} /></Line>}
          {kind && sources && !list?.length && <p className="text-xs text-warn">{sources.notes[0] ?? `No ${kind} was found.`}</p>}
          {kind && <Line label="Frames per second"><Select label="Frame rate" className="flex-1" value={fps} onChange={setFps} options={["15", "24", "30", "60"].map((x) => ({ value: x, label: x }))} /></Line>}
          {kind && <Line label="Microphone too"><Switch label="Record the microphone too" checked={voice} onCheckedChange={setVoice} /></Line>}
          {(voice || !kind) && <Line label="Microphone"><Mic className="size-3.5 text-faint" aria-hidden /><Select label="Microphone" className="min-w-0 flex-1" value={mic} onChange={setMic} options={[{ value: "", label: "Like the system" }, ...inputs.map((x) => ({ value: x, label: x }))]} /></Line>}
          {project && <Line label="Play the timeline"><Switch label="Play the timeline while recording" checked={along} onCheckedChange={setAlong} /><span className="text-xs text-faint">Use headphones, or the microphone hears it.</span></Line>}
          <p className="text-xs text-faint">The system may ask whether BakuEdit may use the microphone, the camera or the screen. The recording starts at the playhead after a short countdown.</p>
        </div>
      )}
    </Dialog>
  );
}
const Line = ({ label, children }: { label: string; children: React.ReactNode }) => <div className="flex min-h-7 items-center gap-2"><span className="w-32 shrink-0 text-muted">{label}</span>{children}</div>;
