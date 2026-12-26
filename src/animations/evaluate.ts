import type { Clip, Ease, Keyframe, RampPoint, Ticks } from "@/types/project";
import { clamp } from "@/lib/utils";

/** The same rules as `crates/engine/src/anim.rs`. `tests/fixtures/easing.json` keeps the two in step. */
export function ease(e: Ease, input: number): number {
  const x = clamp(input, 0, 1);
  if (typeof e !== "string") return bezier(clamp(e[0], 0, 1), e[1], clamp(e[2], 0, 1), e[3], x);
  switch (e) {
    case "easeIn":
      return x * x * x;
    case "easeOut":
      return 1 - (1 - x) ** 3;
    case "easeInOut":
      return x < 0.5 ? 4 * x * x * x : 1 - (2 - 2 * x) ** 3 / 2;
    case "bounce":
      return bounce(x);
    case "elastic":
      return x === 0 || x === 1 ? x : 2 ** (-10 * x) * Math.sin(((x * 10 - 0.75) * 2 * Math.PI) / 3) + 1;
    case "step":
      return x < 1 ? 0 : 1;
    default:
      return x;
  }
}
function bounce(x: number): number {
  const [n, d] = [7.5625, 2.75];
  const f = (o: number, add: number) => n * (x - o / d) ** 2 + add;
  if (x < 1 / d) return n * x * x;
  if (x < 2 / d) return f(1.5, 0.75);
  if (x < 2.5 / d) return f(2.25, 0.9375);
  return f(2.625, 0.984375);
}
function bezier(x1: number, y1: number, x2: number, y2: number, x: number): number {
  const at = (a: number, b: number, t: number) => 3 * (1 - t) * (1 - t) * t * a + 3 * (1 - t) * t * t * b + t * t * t;
  let [lo, hi] = [0, 1];
  for (let i = 0; i < 40; i++) {
    const mid = (lo + hi) / 2;
    if (at(x1, x2, mid) < x) lo = mid;
    else hi = mid;
  }
  return at(y1, y2, (lo + hi) / 2);
}

/** Value of a keyframed parameter at `t`, counted from the start of the clip */
export function keyframes(k: Keyframe[] | undefined, t: Ticks): number | undefined {
  const first = k?.[0];
  if (!k || !first) return undefined;
  if (t <= first.t) return first.v;
  let i = k.findIndex((p) => p.t > t);
  if (i < 0) i = k.length;
  const a = k[i - 1]!;
  const b = k[i];
  return b ? a.v + (b.v - a.v) * ease(a.e, (t - a.t) / (b.t - a.t)) : a.v;
}
export const valueAt = (c: Clip, path: string, t: Ticks, fixed: number) => keyframes(c.keyframes?.[path], t) ?? fixed;

/** How much source a clip has played after `t` */
export function consumed(c: Pick<Clip, "ramp" | "duration" | "speed">, t: Ticks): Ticks {
  const r = c.ramp ?? [];
  if (!r.length || c.duration <= 0) return Math.round(t * c.speed);
  const d = c.duration;
  const x = t / d;
  const [a, z] = [r[0]!, r[r.length - 1]!];
  if (x < 0) return Math.round(t * a.speed * c.speed);
  let sum = 0;
  const piece = (x0: number, s0: number, x1: number, s1: number) => {
    if (x > x0 && x1 > x0) {
      const e = Math.min(x, x1);
      const se = s0 + ((s1 - s0) * (e - x0)) / (x1 - x0);
      sum += ((e - x0) * (s0 + se)) / 2;
    }
  };
  piece(0, a.speed, a.at, a.speed);
  for (let i = 1; i < r.length; i++) piece(r[i - 1]!.at, r[i - 1]!.speed, r[i]!.at, r[i]!.speed);
  piece(z.at, z.speed, Infinity, z.speed);
  return Math.round(sum * d * c.speed);
}
/** Position in the source for `t` from the start of the clip */
export function sourceTime(c: Clip, t: Ticks): Ticks {
  if (c.freeze) return c.sourceIn;
  const used = consumed(c, t);
  return c.reversed ? c.sourceIn + consumed(c, c.duration) - used : c.sourceIn + used;
}
/** The inverse of `sourceTime`, for markers of the source such as beats */
export function clipTime(c: Clip, source: Ticks): Ticks | undefined {
  if (c.freeze) return undefined;
  const total = consumed(c, c.duration);
  const want = c.reversed ? c.sourceIn + total - source : source - c.sourceIn;
  if (want < 0 || want > total) return undefined;
  if (!c.ramp?.length) return Math.round(want / c.speed);
  let [lo, hi] = [0, c.duration];
  for (let i = 0; i < 50 && hi - lo > 1; i++) {
    const mid = (lo + hi) / 2;
    if (consumed(c, mid) < want) lo = mid;
    else hi = mid;
  }
  return Math.round((lo + hi) / 2);
}
const speedAt = (r: RampPoint[], x: number) => {
  const first = r[0]!;
  if (x <= first.at) return first.speed;
  for (let i = 1; i < r.length; i++) {
    const [a, b] = [r[i - 1]!, r[i]!];
    if (x <= b.at) return b.at > a.at ? a.speed + ((b.speed - a.speed) * (x - a.at)) / (b.at - a.at) : b.speed;
  }
  return r[r.length - 1]!.speed;
};
/** The part of a ramp between two shares of the clip, stretched to the whole length. Outside of 0 to 1 the speed stays. */
export function rampSlice(r: RampPoint[] | undefined, a: number, b: number): RampPoint[] | undefined {
  if (!r?.length || b <= a) return r;
  const inside = r.filter((p) => p.at > a && p.at < b).map((p) => ({ at: (p.at - a) / (b - a), speed: p.speed }));
  return [{ at: 0, speed: speedAt(r, a) }, ...inside, { at: 1, speed: speedAt(r, b) }];
}
