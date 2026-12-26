/** Speed of edits in a large project: yarn bench */
import { describe, test } from "vitest";
import { SECOND as S } from "@/lib/time";
import { start, video } from "@/test/engine";
import * as ops from "@/timeline/ops";

const TRACKS = 8, CLIPS = 250;
const p = (() => {
  let q = start(video("a", 10));
  for (let i = 1; i < TRACKS; i++) q = ops.addTrack(q, q.root, "video");
  return { ...q, sequences: q.sequences.map((s) => ({ ...s, tracks: s.tracks.map((t, k) => (t.kind === "video" ? { ...t, clips: Array.from({ length: CLIPS }, (_, i) => ({ ...ops.newClip("media", "a", 2 * S, { media: "a" }), id: `${k}-${i}`, start: i * 2 * S })) } : t)) })) };
})();
const id = "4-120";
/** The median of 60 runs, after some to warm up */
const bench = (name: string, f: () => void) => test(name, () => {
  const times = Array.from({ length: 80 }, () => {
    const t = performance.now();
    f();
    return performance.now() - t;
  }).slice(20).sort((a, b) => a - b);
  console.log(`| ${name} | ${times[30]!.toFixed(1)} ms |`);
});
describe.runIf(process.env.BENCH)(`${TRACKS * CLIPS} clips on ${TRACKS} tracks`, () => {
  bench("trim with ripple", () => void ops.trim(p, p.root, id, "end", -S, true));
  bench("move", () => void ops.move(p, p.root, [id], 700 * S));
  bench("split all tracks", () => void ops.split(p, p.root, undefined, 241 * S));
  bench("delete with ripple", () => void ops.remove(p, p.root, [id], true));
  bench("find snap points", () => void ops.snapPoints(p, p.root, new Set([id])));
});
