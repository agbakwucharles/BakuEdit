// Drives the real interface against the real engine, through the development bridge.
// Everything happens in a temporary folder that is removed at the end. The footage is drawn by BakuEdit itself.
//
//   cargo build --release --example bridge -p bakuedit-engine && yarn e2e
//   yarn e2e editing export     runs only these steps
//
// BAKUEDIT_BROWSER   path of a Chromium, if Playwright's own is not installed
// BAKUEDIT_BRIDGE    path of the bridge, instead of target/release or target/debug
// BAKUEDIT_SHOTS     folder for screenshots
// BAKUEDIT_KEEP=1    keeps the temporary folder
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";
import { createServer } from "vite";
import { footage, NAMES, SEC } from "./footage.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));
const shots = process.env.BAKUEDIT_SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const dir = mkdtempSync(join(tmpdir(), "bakuedit-e2e-"));
const exe = process.platform === "win32" ? ".exe" : "";
const bin = [process.env.BAKUEDIT_BRIDGE, ...["release", "debug"].map((x) => join(root, "target", x, "examples", `bridge${exe}`))].find((x) => x && existsSync(x));
assert(bin, "Build the bridge first: cargo build --release --example bridge -p bakuedit-engine");

const start = () => new Promise((ok, no) => {
  const p = spawn(bin, [join(dir, "app"), "1451"], { stdio: ["ignore", "pipe", "inherit"] });
  p.stdout.on("data", (d) => String(d).includes("bridge ready") && ok(p));
  p.once("exit", (c) => no(new Error(`The bridge ended with ${c}. Is port 1451 in use?`)));
});
let bridge = await start();
const vite = await createServer({ root, logLevel: "error" });
await vite.listen();

const call = async (cmd, args = {}) => {
  const r = await fetch("http://127.0.0.1:1451", { method: "POST", headers: { "x-bakuedit": "1", origin: "http://localhost:1450" }, body: JSON.stringify({ cmd, ...args }) });
  const body = await r.json();
  if (!r.ok) throw new Error(`${cmd}: ${body.message}`);
  return body;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** Starts a job, or takes the number of one that runs, and waits for its end. */
call.job = async (cmd, args) => {
  const id = typeof cmd === "number" ? cmd : await call(cmd, args);
  for (;;) {
    const j = (await call("jobs")).find((x) => x.id === (id.id ?? id));
    if (j?.state === "done") return j.result;
    if (j && ["failed", "cancelled"].includes(j.state)) throw new Error(`${j.title}: ${j.error?.message ?? j.state}`);
    await sleep(60);
  }
};
const probe = (file) => JSON.parse(execFileSync("ffprobe", ["-v", "error", "-show_streams", "-show_format", "-of", "json", file], { encoding: "utf8" }));
/** Mean color of a part of a frame, 0 to 255 */
const color = (file, at, crop = "iw:ih:0:0") => [...execFileSync("ffmpeg", ["-v", "error", "-ss", String(at), "-i", file, "-frames:v", "1", "-vf", `crop=${crop},scale=1:1:flags=area,format=rgb24`, "-f", "rawvideo", "-"])];

// The test makes no noise.
await call("settingsSet", { value: { volume: 0, autosave: 10 } });
const clips = await footage(call, dir);

const browser = await chromium.launch({ executablePath: process.env.BAKUEDIT_BROWSER || undefined });
const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: shots ? 2 : 1 });
page.setDefaultTimeout(10_000);
const [problems, strangers] = [[], new Set()];
page.on("console", (m) => ["error", "warning"].includes(m.type()) && !m.text().includes("status of 400") && problems.push(m.text()));
page.on("pageerror", (e) => problems.push(e.stack ?? e.message));
page.on("request", (r) => /^https?:/.test(r.url()) && !["localhost", "127.0.0.1"].includes(new URL(r.url()).hostname) && strangers.add(r.url()));

const mac = process.platform === "darwin";
const press = (keys) => page.keyboard.press(keys.replaceAll("Mod", mac ? "Meta" : "Control"));
const button = (name, scope = page) => scope.getByRole("button", { name, exact: typeof name === "string" });
const dialog = page.getByRole("dialog");
const library = (name) => page.getByRole("tablist", { name: "Library" }).getByRole("tab", { name }).click();
const property = (name) => page.getByRole("tablist", { name: "Properties" }).getByRole("tab", { name, exact: true }).click();
const inspector = page.getByRole("complementary", { name: "Inspector" });
const pick = (...paths) => page.evaluate((p) => void (window.pick = () => p), paths);
const until = async (what, test, ms = 8000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(50)) if (await test()) return;
  throw new Error(`This did not happen: ${what}`);
};
const shot = async (name) => {
  if (!shots) return;
  await page.mouse.move(720, 2);
  await sleep(700);
  await page.screenshot({ path: join(shots, `${name}.png`) });
};
const file = join(dir, "test.bakuedit");
/** Saves with the keyboard and reads the file, so that every check looks at what is really stored. */
const saved = async () => {
  const before = existsSync(file) ? readFileSync(file, "utf8") : "";
  await press("Mod+s");
  await until("the project is saved", async () => (await page.getByRole("banner").getByRole("status").textContent()) === "Saved");
  assert(existsSync(file) && (before || readFileSync(file, "utf8")));
  return JSON.parse(readFileSync(file, "utf8"));
};
const main = (p) => p.sequences.find((s) => s.id === p.root);
const track = (p, kind) => main(p).tracks.find((t) => t.kind === kind);
const go = async (time) => {
  const f = page.getByLabel("Position", { exact: true });
  await f.fill(time);
  await f.press("Enter");
};
const drag = async (from, to) => {
  const a = await from.boundingBox();
  await page.mouse.move(a.x + a.width / 2, a.y + a.height / 3);
  await page.mouse.down();
  await page.mouse.move(a.x + a.width / 2 + 12, a.y + a.height / 3 + 12, { steps: 3 });
  await page.mouse.move(to.x, to.y, { steps: 8 });
  await page.mouse.up();
};
const lane = async (i) => page.locator("[data-lane]").nth(i).boundingBox();
const tile = (name) => page.locator("#library").locator("[data-tile]", { hasText: name }).first();
const clip = (name) => page.locator(`[data-clip][aria-label^="${name},"]`).first();
const setSlider = async (label, value) => {
  const f = inspector.getByRole("textbox", { name: label, exact: true }).or(inspector.getByRole("spinbutton", { name: label, exact: true })).first();
  await f.fill(String(value));
  await f.press("Enter");
};

const steps = {
  async home() {
    await page.goto("http://localhost:1450");
    await page.getByRole("heading", { name: "BakuEdit" }).waitFor();
    await page.getByRole("tab", { name: "Templates" }).click();
    await until("thirty templates are listed", async () => (await page.locator("[data-template]").count()) === 30);
    await until("covers are drawn", async () => (await page.locator("[data-template] img").count()) >= 15, 20_000);
    await shot("home");
  },
  async importing() {
    await button("New project").click();
    await pick(...NAMES.map((n) => clips[n]));
    await button("Import", page.locator("#library")).click();
    for (const n of NAMES) await tile(`${n}.mp4`).waitFor();
    const l = await lane(0);
    await drag(tile("Dawn.mp4"), { x: l.x + 3, y: l.y + 20 });
    // Snaps to the end of the clip before it.
    for (const n of ["Sea", "City", "Desert"]) {
      const last = await page.locator("[data-clip]").last().boundingBox();
      await drag(tile(`${n}.mp4`), { x: last.x + last.width + 4, y: l.y + 20 });
    }
    await pick(file);
    const p = await saved();
    const t = track(p, "video");
    assert.deepEqual(t.clips.map((c) => c.name), ["Dawn", "Sea", "City", "Desert"]);
    assert.deepEqual(t.clips.map((c) => c.start / SEC), [0, 6, 12, 18], "the clips touch each other");
  },
  async editing() {
    await go("3");
    await clip("Dawn").click();
    await press("s");
    let p = await saved();
    assert.equal(track(p, "video").clips.length, 5, "split");
    await press("Mod+z");
    p = await saved();
    assert.equal(track(p, "video").clips.length, 4, "undo");
    await press(mac ? "Mod+Shift+z" : "Mod+y");
    p = await saved();
    assert.equal(track(p, "video").clips.length, 5, "redo");
    // The second half goes, and the rest closes up.
    await page.locator("[data-clip]").nth(1).click();
    await press("Shift+Backspace");
    p = await saved();
    assert.deepEqual(track(p, "video").clips.map((c) => c.start / SEC), [0, 3, 9, 15], "ripple delete");
    // Trims with the mouse at the end of the last clip.
    const b = await clip("Desert").boundingBox();
    await page.mouse.move(b.x + b.width - 3, b.y + 20);
    await page.mouse.down();
    await page.mouse.move(b.x + b.width - 80, b.y + 20, { steps: 6 });
    await page.mouse.up();
    p = await saved();
    const d = track(p, "video").clips.at(-1).duration / SEC;
    assert(d < 5 && d > 2, `trimmed to ${d}`);
    await go("4");
    await press("m");
    await clip("Sea").click();
    await press("Mod+c");
    await press("End");
    await press("Mod+v");
    p = await saved();
    assert.equal(track(p, "video").clips.length, 5, "pasted");
    assert.equal(main(p).markers.length, 1, "marker");
    await press("Backspace");
    p = await saved();
    assert.equal(track(p, "video").clips.length, 4, "deleted");
  },
  async presets() {
    await go("1");
    await clip("Dawn").click();
    await library("Text");
    await tile("Cinematic title").dblclick();
    await property("Text");
    await inspector.getByRole("textbox", { name: "Text", exact: true }).first().fill("Four mornings");
    await library("Filters");
    await clip("City").click();
    await tile("Nightlife").dblclick();
    await library("Effects");
    await tile("Bloom").dblclick();
    await library("Transitions");
    await clip("Sea").click();
    await tile("Cross dissolve").dblclick();
    await library("Animations");
    await clip("Desert").click();
    await tile("Zoom in").dblclick();
    const p = await saved();
    const v = track(p, "video").clips;
    const text = track(p, "text").clips[0];
    assert.equal(text.text.content, "Four mornings");
    const [sea, city, desert] = v.slice(1);
    assert.equal(sea.transitionIn?.kind, "crossDissolve");
    assert.equal(city.grade.filter, "nightlife");
    assert.deepEqual(city.effects.map((e) => e.kind), ["bloom"]);
    assert(desert.animations.in, "entrance animation");
  },
  async inspector() {
    await go("0");
    await clip("Dawn").click();
    await property("Picture");
    await inspector.getByRole("button", { name: /keyframe/i }).nth(2).click();
    await go("2.5");
    await setSlider("Scale", 130);
    const p = await saved();
    const c = track(p, "video").clips[0];
    assert.deepEqual(c.keyframes.scale.map((k) => [k.t / SEC, k.v]), [[0, 1], [2.5, 1.3]]);
    await button("Layout of the window").click();
    await page.getByRole("menuitemcheckbox", { name: "Keyframe editor" }).or(page.getByRole("menuitem", { name: /Keyframe editor/ })).click();
    await press("Escape");
    await page.getByRole("region", { name: "Keyframe editor" }).waitFor();
    await clip("Dawn").click();
    await page.getByLabel("Curve of Scale").waitFor();
    for (const x of await page.getByRole("button", { name: /^(Close|Dismiss)( the message)?$/ }).all()) await x.click().catch(() => undefined);
    await shot("keyframes");
    await press("Mod+4");
    await page.getByRole("region", { name: "Keyframe editor" }).waitFor({ state: "detached" });
  },
  async sound() {
    await library("Sounds");
    await page.locator("[data-asset]").first().waitFor();
    await go("0");
    await page.locator("[data-asset]", { hasText: "Lemon Bicycle" }).dblclick();
    await clip("Lemon Bicycle").waitFor();
    let p = await saved();
    const a = track(p, "audio").clips[0];
    const m = p.media.find((x) => x.id === a.media);
    assert.equal(m.asset.license, "CC0-1.0", "the license travels with the project");
    // Cut the music where the pictures end.
    await go("12");
    await clip("Lemon Bicycle").click();
    await press("w");
    await property("Audio");
    await setSlider("Fade out", 1.5);
    p = await saved();
    const x = track(p, "audio").clips[0];
    assert.equal(x.duration / SEC, 12);
    assert.equal(x.audio.fadeOut / SEC, 1.5);
  },
  async captions() {
    const srt = join(dir, "words.srt");
    writeFileSync(srt, "1\n00:00:04,000 --> 00:00:06,000\nThe sea is calm today\n\n2\n00:00:06,200 --> 00:00:08,000\nand the wind is kind.\n");
    await library("Captions");
    await pick(srt);
    await button("Import", page.locator("#library")).click();
    await until("two captions are listed", async () => (await page.locator("li[data-cue], [data-cue]").count()) >= 2);
    await pick(file);
    const p = await saved();
    assert.deepEqual(track(p, "caption").clips.map((c) => [c.start / SEC, c.text.content]), [[4, "The sea is calm today"], [6.2, "and the wind is kind."]]);
  },
  async playback() {
    await go("0");
    const at = async () => (await call("status")).time / SEC;
    const t0 = Date.now();
    await press("Space");
    await sleep(2500);
    const [t, real] = [await at(), (Date.now() - t0) / 1000];
    await press("Space");
    assert(Math.abs(t - real) < 0.5, `played ${t.toFixed(2)} s in ${real.toFixed(2)} s`);
    const s = await call("status");
    assert.equal(s.error, null);
    console.log(`    ${s.drawn} pictures drawn, ${s.dropped} dropped`);
    await go("5");
    await library("Media");
    await clip("Sea").click();
    await property("Picture");
    await sleep(500);
    // The canvas shows the frame: blue above, and not one flat color.
    const px = await page.locator('canvas[aria-label="Picture at the playhead"]').evaluate((c) => {
      const o = document.createElement("canvas");
      [o.width, o.height] = [8, 8];
      const g = o.getContext("2d");
      g.drawImage(c, 0, 0, 8, 8);
      return [...g.getImageData(0, 0, 8, 8).data];
    });
    assert(new Set(px.filter((_, i) => i % 4 === 0)).size > 8, "the picture has details");
    await shot("editor");
  },
  async export() {
    await saved();
    const out = join(dir, "out.mp4");
    await press("Mod+e");
    await dialog.getByRole("heading", { name: "Export" }).waitFor();
    await pick(out);
    await button("Choose…", dialog).click();
    await button("Small file", dialog).click();
    await shot("export");
    await button("Export", dialog).click();
    await until("the export is done", () => page.locator("[data-toast]").filter({ hasText: "is ready" }).count(), 90_000);
    const { streams, format } = probe(out);
    const v = streams.find((s) => s.codec_type === "video");
    const a = streams.find((s) => s.codec_type === "audio");
    assert.deepEqual([v.codec_name, v.width, v.height, v.r_frame_rate], ["h264", 1920, 1080, "30/1"]);
    assert.equal(a.codec_name, "aac");
    const p = JSON.parse(readFileSync(file, "utf8"));
    const length = Math.max(...main(p).tracks.flatMap((t) => t.clips.map((c) => c.start + c.duration))) / SEC;
    assert(Math.abs(format.duration - length) < 0.1, `${format.duration} s instead of ${length} s`);
    const [r, , b] = color(out, 4.6, "iw/4:ih/6:iw/2:0");
    assert(b > r, "the sky above the sea is blue");
    // The caption is part of the picture: white letters at the bottom.
    assert(Math.max(...color(out, 5, "iw/3:ih/12:iw/3:ih*0.82")) > 90, "caption");
    console.log(`    ${length.toFixed(1)} s, ${(statSync(out).size / 1e6).toFixed(1)} MB`);
  },
  async reopen() {
    await press("Mod+n");
    if (await dialog.count()) await button("Do not save", dialog).click();
    await pick(file);
    await press("Mod+o");
    await clip("Desert").waitFor();
    await press("Shift+a");
    // Unsaved work survives a crash of the whole app.
    await clip("Desert").click();
    await press("Mod+d");
    const p = await page.evaluate(() => document.querySelectorAll("[data-clip]").length);
    await until("the recovery copy is written", async () => (await call("projectRecoverable")).length > 0, 70_000);
    bridge.removeAllListeners("exit");
    bridge.kill("SIGKILL");
    await sleep(300);
    bridge = await start();
    await page.reload();
    await button("Recover").click();
    // The engine was gone for a moment, on purpose.
    problems.splice(0, problems.length, ...problems.filter((m) => !m.includes("ERR_CONNECTION_REFUSED")));
    await until("all clips are back", async () => (await page.locator("[data-clip]").count()) === p);
    await saved();
  },
  async templates() {
    await press("Mod+s");
    await library("Templates");
    await page.locator("#library [data-template='daily-vlog']").click();
    if (await dialog.getByRole("heading", { name: /^Save/ }).count()) await button("Do not save", dialog).click();
    await dialog.getByRole("heading", { name: "Daily vlog" }).waitFor();
    await pick(...NAMES.map((n) => clips[n]));
    await button("Choose several files", dialog).click();
    await until("the places are filled", () => dialog.getByText("Sea.mp4").count());
    await shot("template");
    await button("Create the project", dialog).click();
    await page.locator("[data-clip]").first().waitFor();
    await sleep(800);
    await shot("template-project");
    const out = join(dir, "vlog.bakuedit");
    await pick(out);
    await press("Mod+s");
    await until("saved", () => existsSync(out));
    const p = JSON.parse(readFileSync(out, "utf8"));
    assert.equal(p.media.filter((m) => m.path.startsWith(dir)).length, 4, "four places have files");
  },
  async appearance() {
    await press("Mod+,");
    await dialog.getByRole("tab", { name: "Appearance" }).or(button("Appearance", dialog)).click();
    await dialog.getByRole("combobox", { name: "Theme" }).click();
    await page.getByRole("option", { name: "Light" }).click();
    assert.equal(await page.evaluate(() => document.documentElement.classList.contains("dark")), false);
    await press("Escape");
    await shot("light");
    await press("Mod+,");
    await dialog.getByRole("tab", { name: "Appearance" }).or(button("Appearance", dialog)).click();
    await dialog.getByRole("combobox", { name: "Theme" }).click();
    await page.getByRole("option", { name: "Dark" }).click();
    await press("Escape");
  },
};

const wanted = process.argv.slice(2);
let failed = 0;
try {
  for (const [name, step] of Object.entries(steps)) {
    if (wanted.length && !wanted.includes(name)) continue;
    const t = Date.now();
    try {
      await step();
      assert.deepEqual(problems, [], "the console is clean");
      console.log(`ok    ${name} (${((Date.now() - t) / 1000).toFixed(1)} s)`);
    } catch (e) {
      failed++;
      console.log(`FAIL  ${name}: ${e.message}\n${e.stack?.split("\n").filter((l) => l.includes("run.mjs")).join("\n")}`);
      await page.screenshot({ path: join(shots ?? dir, `failed-${name}.png`) }).catch(() => undefined);
      problems.length = 0;
      // Later steps build on earlier ones.
      break;
    }
  }
  if (!failed) assert.deepEqual([...strangers], [], "nothing outside this computer was asked");
} finally {
  await browser.close();
  await vite.close();
  bridge.removeAllListeners("exit");
  bridge.kill();
  if (process.env.BAKUEDIT_KEEP) console.log(`Kept ${dir}: ${readdirSync(dir).join(", ")}`);
  else rmSync(dir, { recursive: true, force: true, maxRetries: 5 });
}
console.log(failed ? "The test failed." : "All steps passed.");
process.exit(failed ? 1 : 0);
