// Starts the built app and waits until its window works: node scripts/start-check.mjs [program]
// The app writes “ready” when the interface has loaded and talked to the engine. On Linux without a screen use xvfb-run.
import { spawn } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const id = "app.techwithbaku.bakuedit", win = process.platform === "win32";
const bin = process.argv[2] ?? join("target", "release", win ? "bakuedit.exe" : "bakuedit");
const logs = process.platform === "darwin" ? join(homedir(), "Library/Logs", id) : win ? join(process.env.LOCALAPPDATA, id, "logs") : join(process.env.XDG_DATA_HOME ?? join(homedir(), ".local/share"), id, "logs");
const read = () => (existsSync(logs) ? readdirSync(logs).map((f) => join(logs, f)).filter((f) => statSync(f).isFile()).map((f) => readFileSync(f, "utf8")).join("") : "");

const old = read().length;
let out = "", ended;
const p = spawn(bin, [], { stdio: ["ignore", "pipe", "pipe"] });
for (const s of [p.stdout, p.stderr]) s.on("data", (d) => (out += d));
p.on("error", (e) => (ended = e.message));
p.on("exit", (c, s) => (ended = `ended with ${c ?? s}`));
const until = Date.now() + 90_000;
const ready = () => /ready after (\d+) ms/.exec(read().slice(old))?.[0] ?? /ready after (\d+) ms/.exec(out)?.[0];
while (!ready() && !ended && Date.now() < until) await new Promise((r) => setTimeout(r, 200));
const r = ready();
// It also has to stay alive.
if (r) await new Promise((r) => setTimeout(r, 4000));
const crashed = ended;
p.kill();
console.log(read().slice(old) || out);
if (!r || crashed) {
  console.error(out, `\nThe app did not start: ${crashed ?? "no answer from the window after 90 s"}`);
  process.exit(1);
}
console.log(`The app works: ${r}`);
process.exit(0);
