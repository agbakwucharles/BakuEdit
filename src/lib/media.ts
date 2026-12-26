/** Small pictures and waveforms from the engine. A few are made at a time, and each is only asked for once. */
import { useEffect, useState } from "react";
import { bytes, call } from "@/lib/engine";
import type { Media } from "@/types/project";

const LANES = 3;
let running = 0;
const queue: (() => void)[] = [];
async function limited<T>(f: () => Promise<T>): Promise<T> {
  if (running >= LANES) await new Promise<void>((r) => queue.push(r));
  running++;
  try {
    return await f();
  } finally {
    running--;
    queue.shift()?.();
  }
}
function memo<K, T>(key: (k: K) => string, make: (k: K) => Promise<T>) {
  const all = new Map<string, Promise<T>>();
  return (k: K): Promise<T> => {
    const id = key(k);
    let p = all.get(id);
    if (!p) {
      p = limited(() => make(k));
      // A failure may be temporary, for example while a drive is not connected.
      p.catch(() => setTimeout(() => all.delete(id), 10_000));
      all.set(id, p);
    }
    return p;
  };
}
const picture = (b: ArrayBuffer) => {
  if (!b.byteLength) throw new Error("no picture");
  const head = new Uint8Array(b, 0, 2);
  return URL.createObjectURL(new Blob([b], { type: head[0] === 0x89 ? "image/png" : "image/jpeg" }));
};
const byContent = (m: Media) => `${m.fingerprint}${m.path}`;

export const thumb = memo(byContent, async (m: Media) => picture(await bytes("thumb", { media: m })));
export interface Strip { image: HTMLImageElement; count: number; every: number }
export const strip = memo(byContent, async (m: Media): Promise<Strip> => {
  const plan = await call<{ count: number; every: number }>("stripPlan", { media: m });
  const image = new Image();
  image.src = picture(await bytes("strip", { media: m }));
  await image.decode();
  return { image, ...plan };
});
/** Pairs of lowest and highest value, 100 per second, from -127 to 127 */
export const wave = memo(byContent, async (m: Media) => new Int8Array(await bytes("wave", { media: m })));
export const cover = memo((id: string) => id, async (id: string) => picture(await bytes("templateCover", { id })));
export const projectCover = async (path: string) => picture(await bytes("projectCover", { path }));

export function useLoaded<K, T>(load: (k: K) => Promise<T>, k: K | undefined, key: string | undefined): { value?: T; failed: boolean } {
  const [state, set] = useState<{ key?: string; value?: T; failed: boolean }>({ failed: false });
  useEffect(() => {
    if (k === undefined || key === undefined) return;
    let on = true;
    load(k).then(
      (value) => on && set({ key, value, failed: false }),
      () => on && set({ key, failed: true }),
    );
    return () => {
      on = false;
    };
    // The key stands for `k`, which is a new object after unrelated edits.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, load, k === undefined]);
  return state.key === key ? state : { failed: false };
}
export const useThumb = (m: Media | undefined) => useLoaded(thumb, m && m.hasVideo && !m.placeholder ? m : undefined, m ? byContent(m) : undefined);
export const useStrip = (m: Media | undefined) => useLoaded(strip, m?.kind === "video" && !m.placeholder ? m : undefined, m ? byContent(m) : undefined);
export const useWave = (m: Media | undefined) => useLoaded(wave, m?.hasAudio && !m.placeholder ? m : undefined, m ? byContent(m) : undefined);
