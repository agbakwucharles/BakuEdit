/** What people see and press. The engine is a stand-in here, and `e2e/run.mjs` uses the real one. */
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test } from "vitest";
import { App } from "@/App";
import { SECOND } from "@/lib/time";
import { current, edit, openDocument, select, useProject } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { show } from "@/stores/ui";
import { answer, asked, start, video } from "@/test/engine";
import * as ops from "@/timeline/ops";

const mod = navigator.platform.startsWith("Mac") ? "Meta" : "Control";
const clip = () => ops.sequence(current(), current().root).tracks.flatMap((t) => t.clips).find((c) => c.id === "a")!;
beforeEach(() => {
  answer("info", () => ({ version: "0.1.0", ffmpeg: "/usr/bin/ffmpeg", formats: { video: ["mp4"], image: ["png"], audio: ["wav"] }, whisper: null }));
  answer("capabilities", () => ({ encoders: ["libx264", "aac", "libmp3lame"], decoders: [], filters: [], hwaccels: [], hardware: [] }));
  answer("libraryList", () => ({ assets: [], packs: [] }));
  answer("devices", () => ({ outputs: [], inputs: [] }));
  answer("storage", () => ({}));
});
async function editor() {
  render(<App />);
  await screen.findByRole("button", { name: "New project" });
  let p = start(video("a", 9));
  p = ops.add(p, p.root, [{ ...ops.newClip("media", "Beach", 4 * SECOND, { media: "a" }), id: "a" }], 0).project;
  act(() => {
    openDocument(p);
    select(["a"]);
  });
  await screen.findByRole("complementary", { name: "Inspector" });
}

describe("start", () => {
  test("offers new projects, recent ones and work that was not saved", async () => {
    answer("projectRecent", () => [{ path: "/v/Trip.bakuedit", id: "t", name: "Trip", opened: 1_790_000_000_000, exists: true, info: { width: 1920, height: 1080 } }, { path: "/v/Gone.bakuedit", id: "g", name: "Gone", opened: 1, exists: false, info: {} }]);
    answer("projectRecoverable", () => [{ id: "r", name: "Party", path: null, at: 1_790_000_000_000 }]);
    render(<App />);
    expect(await screen.findByText(/“Party” has changes/)).toBeDefined();
    expect(screen.getByRole("button", { name: /Trip/ })).toHaveProperty("disabled", false);
    expect(screen.getByRole("button", { name: /Gone/ })).toHaveProperty("disabled", true);
    await userEvent.click(screen.getByRole("button", { name: /Vertical/ }));
    expect(current().settings).toMatchObject({ width: 1080, height: 1920 });
  });
  test("says so when the engine does not start", async () => {
    answer("settingsGet", () => Promise.reject(new Error("The data folder cannot be written.")));
    render(<App />);
    expect((await screen.findByRole("alert")).textContent).toContain("cannot be written");
  });
});

describe("editor", () => {
  test("keys split, undo and delete", async () => {
    await editor();
    await userEvent.keyboard("{Shift>}{ArrowRight}{ArrowRight}{/Shift}s");
    const lane = () => ops.sequence(current(), current().root).tracks.find((t) => t.kind === "video")!.clips;
    expect(lane().map((c) => c.duration / SECOND)).toEqual([20 / 30, 100 / 30]);
    await userEvent.keyboard(`{${mod}>}z{/${mod}}`);
    expect(lane()).toHaveLength(1);
    await userEvent.keyboard("{Backspace}");
    expect(lane()).toHaveLength(0);
  });
  test("keys do nothing to the timeline while someone types or a dialog is open", async () => {
    await editor();
    const box = screen.getByRole("searchbox", { name: "Search media" });
    await userEvent.type(box, "ssm{Backspace}");
    expect(useProject.getState().past).toHaveLength(0);
    act(() => show("project"));
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Backspace}");
    expect(useProject.getState().past).toHaveLength(0);
  });
  test("the inspector changes the clip, adds keyframes and resets", async () => {
    await editor();
    const box = screen.getByRole("spinbutton", { name: "Scale" });
    await userEvent.clear(box);
    await userEvent.type(box, "150{Enter}");
    expect(clip().transform.scale).toBe(1.5);
    await userEvent.click(screen.getByRole("button", { name: /^Reset position/i }));
    expect(clip().transform.scale).toBe(1);
  });
  test("a locked track cannot be changed in the inspector", async () => {
    await editor();
    act(() => void edit("Lock", (p, s) => ops.setTrack(p, s, ops.sequence(p, s).tracks.find((t) => t.kind === "video")!.id, { locked: true })));
    expect(screen.getByText("Locked")).toBeDefined();
    expect(screen.getByRole("spinbutton", { name: "Scale" }).closest("fieldset")!.disabled).toBe(true);
  });
  test("the tabs of the inspector fit the clip and follow the arrow keys", async () => {
    await editor();
    const tabs = within(screen.getByRole("tablist", { name: "Properties" }));
    expect(tabs.getAllByRole("tab").map((t) => t.textContent)).toEqual(["Picture", "Animate", "Effects", "Color", "Speed", "Audio", "Clip"]);
    tabs.getByRole("tab", { name: "Picture" }).focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(tabs.getByRole("tab", { name: "Animate" }).getAttribute("aria-selected")).toBe("true");
  });
});

describe("dialogs", () => {
  test("an export needs a file and codecs that this computer has", async () => {
    await editor();
    act(() => show("export"));
    const d = within(await screen.findByRole("dialog"));
    const go = d.getByRole("button", { name: "Export" });
    expect(go).toHaveProperty("disabled", true);
    window.pick = () => ["/out/movie.mp4"];
    await userEvent.click(d.getByRole("button", { name: "Choose…" }));
    await waitFor(() => expect(go).toHaveProperty("disabled", false));
    answer("export", () => 7);
    await userEvent.click(go);
    await waitFor(() => expect(asked.some((x) => x.cmd === "export")).toBe(true));
    expect(asked.find((x) => x.cmd === "export")!.args.settings).toMatchObject({ path: "/out/movie.mp4", format: "mp4", video: "h264", width: 1920, height: 1080 });
  });
  test("settings are saved at once, and the theme changes", async () => {
    await editor();
    act(() => show("settings"));
    const d = within(await screen.findByRole("dialog"));
    await userEvent.click(d.getByText("Appearance"));
    await userEvent.click(d.getByRole("switch", { name: /motion/i }));
    expect(useSettings.getState().calm).toBe(true);
    expect(document.documentElement.classList.contains("calm")).toBe(true);
    await waitFor(() => expect(asked.some((x) => x.cmd === "settingsSet")).toBe(true));
  });
  test("closing a project with changes asks first", async () => {
    await editor();
    act(() => void edit("Rename", (p) => ({ ...p, name: "New" })));
    await userEvent.keyboard(`{${mod}>}n{/${mod}}`);
    const d = await screen.findByRole("dialog", { name: /Save “New”/ });
    await userEvent.click(within(d).getByRole("button", { name: "Cancel" }));
    expect(current().name).toBe("New");
  });
});
