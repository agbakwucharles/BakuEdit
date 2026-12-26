import type { Rate, Ticks } from "@/types/project";

/** Divisible by all common frame rates and sample rates, so that positions never collect rounding errors. */
export const SECOND = 705_600_000;

/** Start of a frame. The same rounding as `Rate::frame_to_ticks` in the engine. */
export function frameToTicks(r: Rate, frame: number): Ticks {
  return Number((BigInt(Math.round(frame)) * BigInt(SECOND) * BigInt(r.den) + BigInt(r.num) - 1n) / BigInt(r.num));
}
/** The frame that is visible at a time */
export function ticksToFrame(r: Rate, t: Ticks): number {
  const n = BigInt(Math.round(t)) * BigInt(r.num);
  const d = BigInt(SECOND) * BigInt(r.den);
  return Number(n >= 0n ? n / d : -((-n + d - 1n) / d));
}
/** Start of the closest frame */
export function snapToFrame(r: Rate, t: Ticks): Ticks {
  const f = ticksToFrame(r, t);
  const [a, b] = [frameToTicks(r, f), frameToTicks(r, f + 1)];
  return t - a <= b - t ? a : b;
}
export const frame = (r: Rate): Ticks => frameToTicks(r, 1);
export const fps = (r: Rate) => r.num / r.den;
export const seconds = (t: Ticks) => t / SECOND;
export const ticks = (s: number): Ticks => Math.round(s * SECOND);
export const showFps = (r: Rate) => String(Math.round(fps(r) * 1000) / 1000);
export function parseFps(s: string): Rate | undefined {
  const v = Number(s);
  if (!Number.isFinite(v) || v < 1 || v > 240) return undefined;
  for (const [x, num] of [[23.976, 24000], [29.97, 30000], [47.952, 48000], [59.94, 60000], [119.88, 120000]] as const) if (Math.abs(v - x) < 0.005) return { num, den: 1001 };
  return Number.isInteger(v) ? { num: v, den: 1 } : { num: Math.round(v * 1000), den: 1000 };
}

const two = (n: number) => String(n).padStart(2, "0");
/** Hours, minutes, seconds and frames */
export function timecode(r: Rate, t: Ticks): string {
  const f = ticksToFrame(r, Math.max(0, t));
  const base = Math.round(fps(r));
  const s = Math.floor(f / base);
  return `${two(Math.floor(s / 3600))}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}:${two(f % base)}`;
}
/** Accepts 12, 1:05, 00:00:12:10 and 12.5s */
export function parseTimecode(r: Rate, s: string): Ticks | undefined {
  const x = s.trim();
  if (/^\d+(\.\d+)?s$/.test(x)) return ticks(parseFloat(x));
  const p = x.split(/[:;]/).map(Number);
  if (!x || p.some((n) => !Number.isFinite(n) || n < 0) || p.length > 4) return undefined;
  const base = Math.round(fps(r));
  if (p.length < 4) return ticks(p.reduce((a, n) => a * 60 + n, 0));
  return frameToTicks(r, ((p[0]! * 60 + p[1]!) * 60 + p[2]!) * base + p[3]!);
}
export function clock(sec: number, digits = 0): string {
  const s = Math.max(0, sec);
  const m = Math.floor(s / 60);
  const rest = (s % 60).toFixed(digits).padStart(digits ? 3 + digits : 2, "0");
  return m >= 60 ? `${Math.floor(m / 60)}:${two(m % 60)}:${rest}` : `${m}:${rest}`;
}
