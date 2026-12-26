import { create } from "zustand";
import { bytes, call } from "@/lib/engine";
import { frame, snapToFrame } from "@/lib/time";

import { duration, here, synced, useProject } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { report } from "@/stores/toasts";
import type { Ticks } from "@/types/project";

export interface Status { playing: boolean; time: Ticks; rate: number; drawn: number; dropped: number; cost: number; cachedMb: number; peaks: Record<string, [number, number]>; preparing: number; warnings: string[]; error: string | null; audio: boolean }
interface Player {
  time: Ticks;
  playing: boolean;
  rate: number;
  loop: boolean;
  /** Shows the picture without effects and colors */
  plain: boolean;
  status: Status | null;
}
export const usePlayer = create<Player>(() => ({ time: 0, playing: false, rate: 1, loop: false, plain: false, status: null }));

export function configure(): Promise<unknown> {
  const s = useSettings.getState();
  return call("configure", { config: { height: s.previewHeight, proxies: true, plain: usePlayer.getState().plain, hardware: s.previewHardware, memory: s.memoryMb || 512, device: s.outputDevice, volume: s.volume } }).catch(report);
}

let wanted: Ticks | undefined;
let busy = false;
/** Moves the playhead. While one request runs, only the newest position waits. */
export function seek(t: Ticks): void {
  const p = useProject.getState().project;
  if (!p) return;
  const time = Math.max(0, snapToFrame(p.settings.fps, t));
  usePlayer.setState({ time });
  wanted = time;
  if (busy) return;
  busy = true;
  void (async () => {
    while (wanted !== undefined) {
      const x = wanted;
      wanted = undefined;
      await call("seek", { time: x }).catch(report);
    }
    busy = false;
  })();
}
export const step = (frames: number) => {
  pause();
  const { p } = here();
  seek(usePlayer.getState().time + frames * frame(p.settings.fps) + 1);
};
export async function play(rate = usePlayer.getState().rate): Promise<void> {
  const { s } = here();
  const end = duration();
  const { loop, time } = usePlayer.getState();
  const range = loop && s.inPoint !== undefined && s.outPoint !== undefined && s.outPoint > s.inPoint ? [s.inPoint, s.outPoint] : null;
  const last = range ? range[1]! : end;
  if (!end) return;
  const from = range ? (time >= range[0]! && time < last ? time : range[0]!) : rate > 0 && time >= last - frame(here().p.settings.fps) ? 0 : time;
  usePlayer.setState({ playing: true, rate, time: from });
  try {
    await synced();
    await call("play", { from, rate, looped: loop, range });
    void watch();
  } catch (e) {
    usePlayer.setState({ playing: false });
    report(e);
  }
}
export function pause(): void {
  if (!usePlayer.getState().playing) return;
  usePlayer.setState({ playing: false });
  void call<Ticks>("pause").then((time) => usePlayer.setState({ time }), report);
}
export const toggle = () => (usePlayer.getState().playing ? pause() : void play());
export function stop(): void {
  pause();
  seek(0);
}
export const setLoop = (loop: boolean) => {
  usePlayer.setState({ loop });
  if (usePlayer.getState().playing) void play();
};
export const setRate = (rate: number) => (usePlayer.getState().playing ? void play(rate) : usePlayer.setState({ rate }));
export const setPlain = (plain: boolean) => {
  usePlayer.setState({ plain });
  void configure();
};

let watching = false;
/** Follows meters, warnings and the end of playback. */
async function watch(): Promise<void> {
  if (watching) return;
  watching = true;
  for (;;) {
    try {
      const status = await call<Status>("status");
      const mine = usePlayer.getState().playing;
      usePlayer.setState(mine && !status.playing ? { status, playing: false, time: status.time } : { status });
      if (!mine && !status.preparing) break;
    } catch {
      break;
    }
    await new Promise((r) => setTimeout(r, 90));
  }
  watching = false;
}
export const refreshStatus = () => void watch();

/** Shows pictures on a canvas as soon as the engine has them, until the returned function is called. */
export function stream(canvas: HTMLCanvasElement): () => void {
  let on = true;
  const c = canvas.getContext("2d", { alpha: false, desynchronized: true });
  void (async () => {
    let after = 0;
    while (on) {
      try {
        const b = await bytes("picture", { after });
        if (!b.byteLength || !on) continue;
        const h = new DataView(b);
        after = Number(h.getBigUint64(0, true));
        const [time, w, y] = [Number(h.getBigInt64(8, true)), h.getUint32(16, true), h.getUint32(20, true)];
        if (canvas.width !== w || canvas.height !== y) [canvas.width, canvas.height] = [w, y];
        c?.putImageData(new ImageData(new Uint8ClampedArray(b, 32), w, y), 0, 0);
        canvas.dataset.serial = String(after);
        if (usePlayer.getState().playing) usePlayer.setState({ time });
      } catch {
        await new Promise((r) => setTimeout(r, 500));
      }
    }
  })();
  return () => {
    on = false;
  };
}
