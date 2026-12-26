import { sourceTime } from "@/animations/evaluate";
import type { Strip } from "@/lib/media";
import { SECOND } from "@/lib/time";
import type { Clip, Ticks } from "@/types/project";

/** Prepares a canvas for sharp lines and returns its context in CSS pixels. */
export function surface(c: HTMLCanvasElement, w: number, h: number): CanvasRenderingContext2D | null {
  const k = window.devicePixelRatio || 1;
  const [pw, ph] = [Math.max(1, Math.round(w * k)), Math.max(1, Math.round(h * k))];
  if (c.width !== pw || c.height !== ph) [c.width, c.height] = [pw, ph];
  const g = c.getContext("2d");
  g?.setTransform(k, 0, 0, k, 0, 0);
  g?.clearRect(0, 0, w, h);
  return g;
}
/** Pictures of the source along the clip. `from` is the first visible pixel of the clip. */
export function drawStrip(c: HTMLCanvasElement, s: Strip, clip: Clip, zoom: number, from: number, w: number, h: number): void {
  const g = surface(c, w, h);
  if (!g) return;
  const [sw, sh] = [s.image.naturalWidth / s.count, s.image.naturalHeight];
  const tile = Math.max(8, (h * sw) / sh);
  for (let x = Math.floor(from / tile) * tile; x < from + w; x += tile) {
    const t = sourceTime(clip, Math.min(clip.duration, ((x + tile / 2) / zoom) * SECOND));
    const i = Math.max(0, Math.min(s.count - 1, Math.floor(t / SECOND / s.every)));
    g.drawImage(s.image, i * sw, 0, sw, sh, x - from, 0, tile, h);
  }
}
export function drawWave(c: HTMLCanvasElement, wave: Int8Array, clip: Clip, zoom: number, from: number, w: number, h: number, color: string): void {
  const g = surface(c, w, h);
  if (!g) return;
  const n = wave.length / 2;
  const gain = clip.audio.volume * 10 ** (clip.audio.gainDb / 20);
  const at = (px: number) => (sourceTime(clip, (px / zoom) * SECOND) / SECOND) * 100;
  const mid = h / 2;
  g.fillStyle = color;
  g.globalAlpha = clip.audio.muted ? 0.3 : 1;
  for (let x = 0; x < w; x++) {
    let [a, b] = [at(from + x), at(from + x + 1)];
    if (a > b) [a, b] = [b, a];
    const [i0, i1] = [Math.max(0, Math.floor(a)), Math.min(n, Math.max(Math.floor(a) + 1, Math.ceil(b)))];
    // When far away, a few samples per pixel are enough.
    const every = Math.max(1, Math.floor((i1 - i0) / 24));
    let [lo, hi] = [0, 0];
    for (let i = i0; i < i1; i += every) {
      lo = Math.min(lo, wave[i * 2]!);
      hi = Math.max(hi, wave[i * 2 + 1]!);
    }
    const [y0, y1] = [mid - Math.min(1, (hi / 127) * gain) * (mid - 1), mid - Math.max(-1, (lo / 127) * gain) * (mid - 1)];
    g.fillRect(x, y0, 1, Math.max(1, y1 - y0));
  }
}
const STEPS = [1 / 120, 1 / 60, 1 / 30, 0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600, 7200];
/** Seconds between two labels, so that they stay readable */
export const labelStep = (zoom: number, fps: number) => STEPS.find((s) => s * zoom >= 78 && s >= 1 / fps - 1e-6) ?? 14400;

export const toTime = (px: number, zoom: number): Ticks => Math.round((px / zoom) * SECOND);
