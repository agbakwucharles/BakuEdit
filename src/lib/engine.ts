/** The one connection to the engine. The desktop app uses Tauri, and the development server a local bridge. */
import { invoke, isTauri } from "@tauri-apps/api/core";
import { message } from "@/lib/utils";

export const desktop = isTauri();
const BRIDGE = (import.meta.env.VITE_BRIDGE as string | undefined) ?? "http://localhost:1451";

export class EngineError extends Error {
  constructor(
    readonly kind: string,
    text: string,
  ) {
    super(text);
  }
}
const fail = (e: unknown) => (e instanceof EngineError ? e : new EngineError(typeof e === "object" && e && "kind" in e ? String((e as { kind: unknown }).kind) : "internal", message(e)));

async function send(cmd: string, args: object): Promise<unknown> {
  const request = { cmd, ...args };
  if (desktop) return invoke("engine", { request }).catch((e: unknown) => Promise.reject(fail(e)));
  let r: Response;
  try {
    r = await fetch(BRIDGE, { method: "POST", headers: { "x-bakuedit": "1", "content-type": "application/json" }, body: JSON.stringify(request) });
  } catch {
    throw new EngineError("offline", "The engine does not answer. Start it with “yarn bridge <folder>”.");
  }
  if (!r.ok) throw fail(await r.json().catch(() => ({ kind: "internal", message: r.statusText })));
  return r.headers.get("content-type") === "application/octet-stream" ? r.arrayBuffer() : r.json();
}
export const call = <T = null>(cmd: string, args: object = {}) => send(cmd, args) as Promise<T>;
export const bytes = (cmd: string, args: object = {}) => send(cmd, args) as Promise<ArrayBuffer>;
