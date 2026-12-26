import { describe, expect, test } from "vitest";
import { clipTime, consumed, ease, keyframes, rampSlice, sourceTime } from "@/animations/evaluate";
import { SECOND } from "@/lib/time";
import { newClip } from "@/timeline/ops";
import type { Ease } from "@/types/project";
import cases from "../../tests/fixtures/easing.json";

test("easing gives the same numbers as the engine", () => {
  expect(cases.length).toBeGreaterThan(40);
  for (const [e, x, y] of cases as unknown as [Ease, number, number][]) expect(ease(e, x), `${JSON.stringify(e)} at ${x}`).toBeCloseTo(y, 6);
});
test("keyframes hold before the first and after the last", () => {
  const k = [{ t: 10, v: 1, e: "linear" as const }, { t: 20, v: 3, e: "step" as const }, { t: 30, v: 5, e: "linear" as const }];
  expect([0, 10, 15, 20, 29, 30, 99].map((t) => keyframes(k, t))).toEqual([1, 1, 2, 3, 3, 5, 5]);
  expect(keyframes([], 3)).toBeUndefined();
});
describe("speed", () => {
  const clip = (v: object) => ({ ...newClip("media", "", 4 * SECOND), sourceIn: SECOND, ...v });
  test("constant, reversed and frozen", () => {
    expect(sourceTime(clip({ speed: 2 }), SECOND)).toBe(3 * SECOND);
    expect(sourceTime(clip({ speed: 2, reversed: true }), 0)).toBe(9 * SECOND);
    expect(sourceTime(clip({ freeze: true }), 3 * SECOND)).toBe(SECOND);
  });
  test("a ramp uses the mean speed, and its inverse finds the way back", () => {
    const c = clip({ ramp: [{ at: 0, speed: 0.5 }, { at: 1, speed: 2.5 }] });
    expect(consumed(c, c.duration)).toBe(6 * SECOND);
    for (const t of [0.3, 1, 2.2, 3.9]) expect(clipTime(c, sourceTime(c, t * SECOND))! / SECOND).toBeCloseTo(t, 4);
  });
  test("both halves of a cut ramp use as much source as the whole", () => {
    const c = clip({ ramp: [{ at: 0, speed: 1 }, { at: 0.3, speed: 3 }, { at: 1, speed: 0.4 }] });
    const part = (a: number, b: number) => consumed({ ...c, duration: (b - a) * c.duration, ramp: rampSlice(c.ramp, a, b) }, (b - a) * c.duration);
    expect(part(0, 0.45) + part(0.45, 1)).toBeCloseTo(consumed(c, c.duration), -2);
  });
});
