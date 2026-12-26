import { expect, test } from "vitest";
import { clock, frame, frameToTicks, parseFps, parseTimecode, SECOND, showFps, snapToFrame, ticksToFrame, timecode } from "@/lib/time";

const RATES = [[24, 1], [24000, 1001], [25, 1], [30, 1], [30000, 1001], [50, 1], [60, 1], [60000, 1001], [120, 1]].map(([num, den]) => ({ num: num!, den: den! }));

test("a frame number survives the way to ticks and back, also after ten hours", () => {
  for (const r of RATES) {
    for (const n of [0, 1, 2, 29, 30, 1001, 17982, 1_080_000]) {
      const t = frameToTicks(r, n);
      expect(ticksToFrame(r, t)).toBe(n);
      if (n) expect(ticksToFrame(r, t - 1)).toBe(n - 1);
      expect(snapToFrame(r, t + frame(r) * 0.4)).toBe(t);
      expect(snapToFrame(r, t - frame(r) * 0.4)).toBe(t);
    }
  }
});
test("common rates and sample rates have whole ticks", () => {
  for (const n of [24, 25, 30, 48, 50, 60, 120, 44100, 48000, 96000]) expect(SECOND % n).toBe(0);
});
test("timecodes", () => {
  const r = { num: 30, den: 1 };
  expect(timecode(r, 3661.5 * SECOND)).toBe("01:01:01:15");
  expect(parseTimecode(r, "01:01:01:15")).toBe(3661.5 * SECOND);
  expect(parseTimecode(r, "1:05")).toBe(65 * SECOND);
  expect(parseTimecode(r, "12.5s")).toBe(12.5 * SECOND);
  for (const bad of ["", "x", "1:2:3:4:5", "-3", "1::2:x"]) expect(parseTimecode(r, bad)).toBeUndefined();
});
test("frame rates", () => {
  expect(parseFps("29.97")).toEqual({ num: 30000, den: 1001 });
  expect(parseFps("23.976")).toEqual({ num: 24000, den: 1001 });
  expect(parseFps("60")).toEqual({ num: 60, den: 1 });
  expect(showFps({ num: 30000, den: 1001 })).toBe("29.97");
  for (const bad of ["0", "241", "abc", ""]) expect(parseFps(bad)).toBeUndefined();
});
test("clock", () => {
  expect([clock(5), clock(65.25, 1), clock(3725)]).toEqual(["0:05", "1:05.3", "1:02:05"]);
});
