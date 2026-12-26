import { describe, expect, test } from "vitest";
import { frame, SECOND, snapToFrame, ticksToFrame, frameToTicks } from "@/lib/time";
import { sound, start, video } from "@/test/engine";
import * as ops from "@/timeline/ops";
import type { Clip, Project } from "@/types/project";
import { sourceTime } from "@/animations/evaluate";

const S = SECOND;
const lane = (p: Project, kind = "video") => ops.sequence(p, p.root).tracks.find((t) => t.kind === kind)!;
const shape = (p: Project, kind = "video") => lane(p, kind).clips.map((c) => [c.name, c.start / S, c.duration / S]);
/** Three clips of four seconds, each from a source of ten, starting at second two */
function three(): Project {
  let p = start(video("a", 10), video("b", 10), video("c", 10));
  ["a", "b", "c"].forEach((m, i) => {
    p = ops.add(p, p.root, [{ ...ops.newClip("media", m, 4 * S, { media: m }), id: m, sourceIn: 2 * S }], i * 4 * S).project;
  });
  return p;
}

describe("editing", () => {
  test("a new project shows the picture above the sound", () => {
    const p = start();
    expect(ops.sequence(p, p.root).tracks.map((t) => t.kind)).toEqual(["audio", "video"]);
  });
  test("split keeps every frame in its place", () => {
    const p = three();
    const q = ops.split(p, p.root, ["b"], 5.5 * S);
    expect(shape(q)).toEqual([["a", 0, 4], ["b", 4, 1.5], ["b", 5.5, 2.5], ["c", 8, 4]]);
    const [x, y] = [lane(p).clips[1]!, lane(q).clips[2]!];
    expect(sourceTime(y, 0)).toBe(sourceTime(x, 1.5 * S));
    expect(ops.split(p, p.root, ["b"], 4 * S)).toBe(p);
  });
  test("trim stops at the end of the source, and ripple moves the rest", () => {
    const p = three();
    const q = ops.trim(p, p.root, "a", "end", 100 * S, true);
    expect(shape(q)).toEqual([["a", 0, 8], ["b", 8, 4], ["c", 12, 4]]);
    const r = ops.trim(p, p.root, "b", "start", 1 * S);
    expect(shape(r)[1]).toEqual(["b", 5, 3]);
    expect(lane(r).clips[1]!.sourceIn).toBe(3 * S);
    // The first clip opens again at its start, and the rest makes room.
    expect(shape(ops.trim(p, p.root, "a", "start", -S, true))).toEqual([["a", 0, 5], ["b", 5, 4], ["c", 9, 4]]);
    expect(lane(ops.trim(p, p.root, "a", "start", -9 * S, true)).clips[0]!.sourceIn).toBe(0);
    // Without ripple there is no room.
    expect(ops.trim(p, p.root, "a", "end", S)).toBe(p);
  });
  test("delete leaves a gap, ripple closes it", () => {
    const p = three();
    expect(shape(ops.remove(p, p.root, ["b"]))).toEqual([["a", 0, 4], ["c", 8, 4]]);
    expect(shape(ops.remove(p, p.root, ["b"], true))).toEqual([["a", 0, 4], ["c", 4, 4]]);
  });
  test("slip changes the source, slide the neighbors", () => {
    const p = three();
    expect(lane(ops.slip(p, p.root, "b", 50 * S)).clips[1]!.sourceIn).toBe(6 * S);
    const q = ops.slide(p, p.root, "b", S);
    expect(shape(q)).toEqual([["a", 0, 5], ["b", 5, 4], ["c", 9, 3]]);
    expect(lane(q).clips[2]!.sourceIn).toBe(3 * S);
  });
  test("speed changes the length and what follows", () => {
    const p = three();
    expect(shape(ops.setSpeed(p, p.root, ["a"], 2))).toEqual([["a", 0, 2], ["b", 2, 4], ["c", 6, 4]]);
  });
  test("picture and sound stay together until they are unlinked", () => {
    const p = three();
    const d = ops.detachAudio(p, p.root, ["a"]).project;
    expect(shape(d, "audio")).toEqual([["a (sound)", 0, 4]]);
    expect(lane(d).clips[0]!.audio.muted).toBe(true);
    const cut = ops.split(d, d.root, ops.partners(ops.sequence(d, d.root), ["a"]), 2 * S);
    expect(shape(cut, "audio").length).toBe(2);
    // The halves are pairs of their own.
    const link = (k: string) => lane(cut, k).clips.map((c) => c.link);
    expect(link("audio")).toEqual(link("video").slice(0, 2));
    expect(new Set(link("audio")).size).toBe(2);
  });
  test("a compound clip and back", () => {
    const p = three();
    const c = ops.compound(p, p.root, ["a", "b"], "Intro");
    expect(shape(c.project)).toEqual([["Intro", 0, 8], ["c", 8, 4]]);
    expect(shape(ops.uncompound(c.project, p.root, c.id!).project)).toEqual(shape(p));
  });
  test("locked tracks do not change", () => {
    const p0 = three();
    const p = ops.setTrack(p0, p0.root, lane(p0).id, { locked: true });
    for (const q of [ops.remove(p, p.root, ["a"], true), ops.split(p, p.root, undefined, S), ops.move(p, p.root, ["a"], S), ops.trim(p, p.root, "a", "start", S), ops.setSpeed(p, p.root, ["a"], 2)]) expect(shape(q)).toEqual(shape(p));
  });
  test("text without words after a cut, and pasted into free space", () => {
    const p = three();
    const q = ops.paste(p, p.root, ops.copy(p, p.root, ["a"]), 2 * S);
    // The place is taken, so the copy lands on a track above.
    expect(q.ids).toHaveLength(1);
    expect(ops.sequence(q.project, p.root).tracks.filter((t) => t.kind === "video").map((t) => t.clips.length)).toEqual([3, 1]);
  });
  test("cuts move to the beats", () => {
    const p = three();
    const q = ops.cutsToBeats(p, p.root, lane(p).id, [1, 3, 5, 7, 9, 11].map((x) => x * S));
    for (const c of lane(q).clips) expect((ops.end(c) / S) % 2).toBe(1);
  });
  test("snapping takes the closest point within reach", () => {
    expect(ops.snapBy([100, 200], [104, 193, 500], 10)).toEqual({ by: 4, at: 104 });
    expect(ops.snapBy([100], [120], 10)).toEqual({ by: 0 });
  });
  test("a file fills a place and keeps the look", () => {
    const slot = video("slot", 3, { placeholder: "Opening", path: "" });
    let p = start(slot);
    p = ops.add(p, p.root, [{ ...ops.newClip("media", "Opening", 3 * S, { media: "slot" }), effects: [{ id: "e", kind: "vhs", enabled: true, params: {} }] }], 0).project;
    const q = ops.fillSlot(p, "slot", video("mine", 20));
    const c = lane(q).clips[0]!;
    expect(ops.mediaOf(q, c)?.name).toBe("mine.mp4");
    expect(q.media.some((m) => m.placeholder)).toBe(false);
    expect([c.duration / S, c.effects?.[0]?.kind]).toEqual([3, "vhs"]);
  });
});

/** The rules of a timeline, whatever has been done to it */
function check(p: Project, what: string): void {
  const r = p.settings.fps;
  const ids = new Set<string>();
  for (const s of p.sequences)
    for (const t of s.tracks) {
      let last = 0;
      for (const c of t.clips) {
        const at = `${what}: ${c.name} on ${t.name}`;
        expect(ids.has(c.id), `${at} has its own id`).toBe(false);
        ids.add(c.id);
        expect(c.start, `${at} does not cover the one before`).toBeGreaterThanOrEqual(last);
        expect(c.duration, at).toBeGreaterThan(0);
        expect(frameToTicks(r, ticksToFrame(r, c.start)), `${at} starts on a frame`).toBe(c.start);
        expect(c.sourceIn, at).toBeGreaterThanOrEqual(0);
        const m = ops.mediaOf(p, c);
        if (m && !c.freeze) expect(Math.max(sourceTime(c, 0), sourceTime(c, c.duration)), `${at} stays inside its source`).toBeLessThanOrEqual(m.duration + 2);
        for (const l of Object.values(c.keyframes ?? {})) for (let i = 1; i < l.length; i++) expect(l[i]!.t).toBeGreaterThan(l[i - 1]!.t);
        last = ops.end(c);
      }
    }
}
test("the rules hold after thousands of random edits, at every frame rate", () => {
  let seed = Number(process.env.SEED ?? 1);
  const rnd = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  const any = <T,>(l: T[]): T => l[Math.floor(rnd() * l.length)]!;
  for (const fps of [{ num: 30, den: 1 }, { num: 24000, den: 1001 }, { num: 60000, den: 1001 }, { num: 25, den: 1 }]) {
    const media = [video("a", 7.3), video("b", 21.17), video("c", 3.05), sound("m", 45.9)];
    let p = start(...media);
    p = { ...p, settings: { ...p.settings, fps } };
    const seen = new Set<string>();
    for (let n = 0; n < 400; n++) {
      const all = ops.sequence(p, p.root).tracks.flatMap((t) => t.clips);
      const pick = (): Clip | undefined => (all.length ? any(all) : undefined);
      const t = snapToFrame(fps, rnd() * 40 * S);
      const by = (rnd() - 0.5) * 12 * S;
      const c = pick();
      const ids = c ? [...ops.partners(ops.sequence(p, p.root), rnd() < 0.3 && all.length > 1 ? [c.id, any(all).id] : [c.id])] : [];
      const kinds: Record<string, () => Project> = {
        add: () => ops.add(p, p.root, [ops.clipFromMedia(p, any(media))], t).project,
        insert: () => ops.insert(p, p.root, [ops.clipFromMedia(p, any(media))], t).project,
        split: () => ops.split(p, p.root, rnd() < 0.5 ? undefined : ids, t),
        move: () => ops.move(p, p.root, ids, by, Math.round((rnd() - 0.5) * 3)),
        trimStart: () => (c ? ops.trim(p, p.root, c.id, "start", by, rnd() < 0.5) : p),
        trimEnd: () => (c ? ops.trim(p, p.root, c.id, "end", by, rnd() < 0.5) : p),
        slip: () => (c ? ops.slip(p, p.root, c.id, by) : p),
        slide: () => (c ? ops.slide(p, p.root, c.id, by) : p),
        speed: () => ops.setSpeed(p, p.root, ids, 0.25 + rnd() * 4, rnd() < 0.7),
        ramp: () => (c ? ops.setRamp(p, p.root, c.id, rnd() < 0.3 ? undefined : [{ at: 0, speed: 0.3 + rnd() * 2 }, { at: 0.5, speed: 0.3 + rnd() * 2 }, { at: 1, speed: 0.3 + rnd() * 2 }]) : p),
        reverse: () => ops.update(p, p.root, ids, (x) => void (x.reversed = !x.reversed)),
        remove: () => (all.length > 6 ? ops.remove(p, p.root, ids, rnd() < 0.5) : p),
        paste: () => (all.length < 30 ? ops.paste(p, p.root, ops.copy(p, p.root, ids), t).project : p),
        freeze: () => (c && all.length < 30 ? ops.freezeAt(p, p.root, c.id, t).project : p),
        detach: () => ops.detachAudio(p, p.root, ids).project,
        gap: () => ops.closeGap(p, p.root, any(ops.sequence(p, p.root).tracks).id, t),
        cutTime: () => ops.removeTime(p, p.root, [{ start: t, end: t + frame(fps) * 20 }], rnd() < 0.5),
        beats: () => ops.cutsToBeats(p, p.root, any(ops.sequence(p, p.root).tracks).id, Array.from({ length: 40 }, (_, i) => snapToFrame(fps, i * 0.93 * S))),
        compound: () => (ids.length ? ops.compound(p, p.root, ids, "C").project : p),
      };
      const name = any(Object.keys(kinds));
      const q = kinds[name]!();
      if (q !== p) seen.add(name);
      check(q, `${name}, step ${n} at ${fps.num}/${fps.den}`);
      p = q;
    }
    expect(seen.size).toBeGreaterThan(15);
  }
}, 30_000);
