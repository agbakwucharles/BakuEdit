import { beforeEach, describe, expect, test } from "vitest";
import { ANIMATIONS, EFFECTS, FILTERS, TEXTS, TRANSITIONS } from "@/animations/presets";
import { can, canClear, canEmbed, estimate, type ExportSettings, FORMATS, SOCIAL } from "@/features/export/settings";
import { curveAt } from "@/features/inspector/ColorTab";
import { combo, COMMANDS, keysOf, showKeys } from "@/lib/commands";
import { pointInSource, pointOnCanvas } from "@/lib/place";
import { flatten, putKey, read, toggleKey, write } from "@/lib/props";
import { shaped, shapeOf } from "@/lib/shape";
import { fieldsOf, fill, slotsOf, stretch, suggestions, type Template, toTemplate } from "@/lib/templates";
import { SECOND } from "@/lib/time";
import { bytes, extension, fileName, folderOf, joinPath, safeName } from "@/lib/utils";
import type { Asset } from "@/stores/library";
import { useSettings } from "@/stores/settings";
import { start, video } from "@/test/engine";
import * as ops from "@/timeline/ops";
import builtin from "../../templates/builtin.json";

const S = SECOND;
const TEMPLATES = builtin as unknown as Template[];

describe("values with and without keyframes", () => {
  const clip = () => ops.newClip("solid", "", 10 * S);
  test("a value without keyframes is changed for the whole clip", () => {
    const c = clip();
    write(c, "scale", 2, S);
    expect([c.transform.scale, c.keyframes]).toEqual([2, undefined]);
  });
  test("with keyframes, a change makes a new one at this moment", () => {
    const c = clip();
    toggleKey(c, "x", 0);
    write(c, "x", 1, 2 * S);
    expect(c.keyframes!.x!.map((k) => [k.t / S, k.v])).toEqual([[0, 0], [2, 1]]);
    expect(read(c, "x", S)).toBeCloseTo(0.5);
    putKey(c, "x", S, 9);
    expect(c.keyframes!.x!.map((k) => k.t / S)).toEqual([0, 1, 2]);
    flatten(c, "x", S);
    expect([c.transform.x, c.keyframes]).toEqual([9, undefined]);
  });
  test("removing the last keyframe keeps what is seen", () => {
    const c = clip();
    toggleKey(c, "grade.contrast", S);
    write(c, "grade.contrast", 0.4, S);
    toggleKey(c, "grade.contrast", S);
    expect([c.keyframes, c.grade?.values.contrast]).toEqual([undefined, 0.4]);
  });
});

test("points go to the canvas and back, whatever the clip looks like", () => {
  const p = start(video("a", 5));
  const c = ops.clipFromMedia(p, video("a", 5, { width: 800, height: 1000 }));
  Object.assign(c.transform, { x: 0.2, y: -0.1, scale: 1.4, scaleX: 0.8, rotation: 33, anchorX: 0.2, anchorY: 0.9, flipH: true });
  const m = { width: 800, height: 1000 };
  for (const [u, v] of [[0, 0], [0.3, 0.8], [1, 0.5]] as const) {
    const [x, y] = pointOnCanvas(p, c, m, 0, u, v);
    const [a, b] = pointInSource(p, c, m, 0, x, y);
    expect([a, b][0]).toBeCloseTo(u, 9);
    expect([a, b][1]).toBeCloseTo(v, 9);
  }
});
test("color curves pass through their points and do not overshoot", () => {
  const p: [number, number][] = [[0, 0.1], [0.3, 0.2], [0.4, 0.8], [1, 0.9]];
  for (const [x, y] of p) expect(curveAt(p, x)).toBeCloseTo(y, 9);
  let last = 0;
  for (let x = 0; x <= 1; x += 0.01) {
    const y = curveAt(p, x);
    expect(y).toBeGreaterThanOrEqual(last - 1e-9);
    last = y;
  }
  expect(last).toBeLessThanOrEqual(0.9 + 1e-9);
});
test("shapes keep the short side", () => {
  const hd = { width: 1920, height: 1080 };
  expect(shaped(hd, [9, 16])).toEqual({ width: 1080, height: 1920 });
  expect(shaped(hd, [21, 9])).toEqual({ width: 2520, height: 1080 });
  expect(shaped({ width: 1080, height: 1920 }, [16, 9])).toEqual(hd);
  expect(shapeOf(hd)?.name).toBe("16:9");
  expect(shapeOf({ width: 1000, height: 777 })).toBeUndefined();
});

describe("templates", () => {
  test("all thirty are there with places, and their ids are unique", () => {
    expect(TEMPLATES).toHaveLength(30);
    expect(new Set(TEMPLATES.map((t) => t.id)).size).toBe(30);
    for (const t of TEMPLATES) expect(slotsOf(t.project).length + fieldsOf(t.project).length, t.name).toBeGreaterThan(1);
  });
  test("filling puts files and texts into place, and the rest stays", () => {
    for (const t of TEMPLATES) {
      const [slot] = slotsOf(t.project);
      const [field] = fieldsOf(t.project);
      const p = fill(t, { name: "Mine", slots: { [slot!.id]: video("mine", 60) }, texts: field ? { [field.id]: "Hello" } : {}, size: [1080, 1080], pace: 1 });
      expect(p.id).not.toBe(t.project.id);
      expect([p.name, p.settings.width, p.origin?.template]).toEqual(["Mine", 1080, t.id]);
      expect(slotsOf(p)).toHaveLength(slotsOf(t.project).length - 1);
      if (field) expect(fieldsOf(p).find((c) => c.id === field.id)?.text?.content).toBe("Hello");
      expect(p.sequences.flatMap((s) => s.tracks.flatMap((k) => k.clips)).length).toBe(t.project.sequences.flatMap((s) => s.tracks.flatMap((k) => k.clips)).length);
    }
  });
  test("another pace keeps clips that touch together", () => {
    for (const t of TEMPLATES) {
      const q = stretch(t.project, 1.25);
      for (const [i, s] of q.sequences.entries())
        for (const [j, k] of s.tracks.entries())
          for (const [n, c] of k.clips.entries()) {
            const [a, b] = [t.project.sequences[i]!.tracks[j]!.clips[n - 1], t.project.sequences[i]!.tracks[j]!.clips[n]!];
            if (a && ops.end(a) === b.start) expect(ops.end(k.clips[n - 1]!)).toBe(c.start);
          }
    }
  });
  test("a project becomes a template without the files of its author", () => {
    let p = start(video("a", 9), video("unused", 9));
    p = ops.add(p, p.root, [ops.clipFromMedia(p, p.media[0]!)], 0).project;
    p = ops.add(p, p.root, [{ ...ops.textClip({ content: "Title" }, S), id: "t" }], 0).project;
    const t = toTemplate({ ...p, origin: { template: "x", name: "x", author: "x", license: "x" } }, p.root, { ...TEMPLATES[0]!, id: "mine", name: "Mine" }, { a: "Opening" }, { t: "Headline" });
    expect(t.project.media.map((m) => [m.placeholder, m.name])).toEqual([["Opening", "Opening"]]);
    expect(fieldsOf(t.project).map((c) => c.field)).toEqual(["Headline"]);
    expect(t.project.origin).toBeUndefined();
  });
  test("fitting songs come first", () => {
    const a = (id: string, more: Partial<Asset>) => ({ id, kind: "music", category: "x", moods: [], bpm: null, path: "/x", remote: null, ...more }) as unknown as Asset;
    const l = [a("other", {}), a("mood", { moods: ["warm"] }), a("best", { category: "Lo-fi", moods: ["warm"], bpm: 80 }), a("sfx", { kind: "sfx", category: "Lo-fi" })];
    expect(suggestions(l, { categories: ["Lo-fi"], moods: ["warm"], bpm: [70, 90] }).map((x) => x.id)).toEqual(["best", "mood"]);
  });
});

describe("export settings", () => {
  const s: ExportSettings = { path: "", format: "mp4", video: "h264", audio: "aac", width: 1920, height: 1080, fps: { num: 30, den: 1 }, quality: 70, bitrate: 0, audioBitrate: 192, hardware: false, transparent: false, start: null, end: null, captions: "burn", loudness: null, attribution: false };
  test("the estimate follows size, rate and length", () => {
    expect(estimate({ ...s, bitrate: 8000 }, 60 * S)).toBeCloseTo(((8000 + 192) * 1000 * 60) / 8);
    expect(estimate(s, 20 * S)! / estimate(s, 10 * S)!).toBeCloseTo(2);
    expect(estimate({ ...s, format: "mp3", audio: "mp3" }, 8 * S)).toBe(192_000);
    expect(estimate({ ...s, format: "png" }, S)).toBeUndefined();
  });
  test("every preset names a format and codecs that go together", () => {
    for (const { look, name } of SOCIAL) {
      const f = FORMATS.find((x) => x.id === (look.format ?? "mp4"));
      expect(f, name).toBeDefined();
      if (look.video) expect(f!.video, name).toContain(look.video);
      if (look.audio) expect(f!.audio, name).toContain(look.audio);
    }
  });
  test("what a computer cannot encode is not offered", () => {
    const caps = { encoders: ["libx264"], decoders: [], filters: [], hwaccels: [], hardware: [] };
    expect([can(caps, "h264"), can(caps, "av1"), can(null, "av1")]).toEqual([true, false, true]);
    expect([canClear({ format: "webm", video: "vp9" }), canClear({ format: "mp4", video: "h264" })]).toEqual([true, false]);
    expect([canEmbed({ format: "mp4" }), canEmbed({ format: "gif" })]).toEqual([true, false]);
  });
});

describe("keyboard", () => {
  beforeEach(() => useSettings.setState({ shortcuts: {} }));
  const key = (k: string, more: Partial<KeyboardEvent> = {}) => combo({ key: k, code: "", metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...more });
  test("combinations have one spelling", () => {
    expect(key(" ")).toBe("Space");
    expect(key("S", { shiftKey: true })).toBe("Shift+S");
    expect(key("Delete")).toBe("Backspace");
    expect(key("Shift", { shiftKey: true })).toBe("");
    expect(key("œ", { altKey: true, code: "KeyQ" })).toBe("Alt+Q");
  });
  test("no two commands share their keys, and people can change them", () => {
    const keys = COMMANDS.map((c) => c.keys).filter(Boolean);
    expect(new Set(keys).size).toBe(keys.length);
    useSettings.setState({ shortcuts: { split: "B" } });
    expect([keysOf("split"), showKeys("Left")]).toEqual(["B", "←"]);
  });
});

test("names of files", () => {
  expect([fileName("/a/b.mp4"), fileName("C:\\a\\b.mp4"), folderOf("/a/b.mp4"), extension("/x.y/File.MP4"), extension("/x.y/none")]).toEqual(["b.mp4", "b.mp4", "/a", "mp4", ""]);
  expect([joinPath("/a/", "b"), joinPath("C:\\a", "b")]).toEqual(["/a/b", "C:\\a\\b"]);
  expect([safeName('a/b:"c"'), safeName(".."), safeName(" . ")]).toEqual(["a-b--c-", "Untitled", "Untitled"]);
  expect([bytes(999), bytes(1500), bytes(25_000_000)]).toEqual(["999 B", "1.5 kB", "25 MB"]);
});
test("presets have unique ids and names", () => {
  for (const l of [ANIMATIONS, EFFECTS, FILTERS, TEXTS, TRANSITIONS] as { id: string; name: string }[][]) {
    expect(new Set(l.map((x) => x.id)).size).toBe(l.length);
    expect(new Set(l.map((x) => x.name)).size).toBe(l.length);
  }
});
