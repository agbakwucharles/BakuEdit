import { beforeEach, expect, test } from "vitest";
import { SECOND } from "@/lib/time";
import { addMedia, change, closeDocument, current, edit, enter, focused, isDirty, leave, markSaved, openDocument, pick, redo, select, settle, undo, useProject } from "@/stores/project";
import { start, video } from "@/test/engine";
import * as ops from "@/timeline/ops";

beforeEach(() => {
  let p = start(video("a", 9));
  p = ops.add(p, p.root, [{ ...ops.newClip("media", "a", 2 * SECOND, { media: "a" }), id: "a" }], 0).project;
  openDocument(p);
});
const state = () => useProject.getState();
const x = () => state().project!.sequences[0]!.tracks.flatMap((t) => t.clips).find((c) => c.id === "a")!.transform.x;

test("undo and redo walk through every step, and a new edit ends the redo", () => {
  select(["a"]);
  for (const v of [1, 2, 3]) change("Move", (c) => void (c.transform.x = v));
  undo();
  undo();
  expect(x()).toBe(1);
  redo();
  expect(x()).toBe(2);
  change("Move", (c) => void (c.transform.x = 9));
  expect([state().future.length, state().past.length]).toEqual([0, 3]);
});
test("a drag is one step", () => {
  select(["a"]);
  for (let i = 0; i < 50; i++) change("Move", (c) => void (c.transform.x = i), "drag");
  settle();
  change("Move", (c) => void (c.transform.x = 77), "drag");
  expect(state().past).toHaveLength(2);
  undo();
  expect(x()).toBe(49);
  undo();
  expect(x()).toBe(0);
});
test("an edit without effect is not a step", () => {
  expect(edit("Nothing", (p) => p)).toBe(false);
  expect(state().past).toHaveLength(0);
});
test("saving clears the mark, and going back sets it again", () => {
  select(["a"]);
  change("Move", (c) => void (c.transform.x = 1));
  expect(isDirty(state())).toBe(true);
  markSaved(current(), current(), "/x.bakuedit");
  expect([isDirty(state()), state().file]).toEqual([false, "/x.bakuedit"]);
  undo();
  expect(isDirty(state())).toBe(true);
});
test("a clip and its sound are selected together", () => {
  edit("Detach", (p, seq) => ops.detachAudio(p, seq, ["a"]));
  pick("a");
  expect(state().selection).toHaveLength(2);
  expect(focused(state().project, state().seq, state().selection)?.track.kind).toBe("video");
  pick("a", { alone: true });
  expect(state().selection).toEqual(["a"]);
});
test("a deleted clip is no longer selected, and undo brings it back", () => {
  select(["a"]);
  edit("Delete", (p, seq) => ops.remove(p, seq, ["a"]));
  expect(state().selection).toEqual([]);
  undo();
  expect(state().selection).toEqual(["a"]);
});
test("going into a compound clip and out again", () => {
  let id = "";
  edit("Compound", (p, seq) => {
    const r = ops.compound(p, seq, ["a"], "Inside");
    id = r.id!;
    return r.project;
  });
  const root = current().root;
  const inside = ops.findClip(ops.sequence(current(), root), id)!.clip.sequence!;
  enter(inside);
  expect([state().seq, state().trail]).toEqual([inside, [root]]);
  leave();
  expect(state().seq).toBe(root);
});
test("the same file is only added once", () => {
  const [m] = addMedia([{ ...video("other", 9), path: "/media/a.mp4", fingerprint: "a" }]);
  expect([m!.id, current().media.length]).toEqual(["a", 1]);
  closeDocument();
  expect(state().project).toBeNull();
});
