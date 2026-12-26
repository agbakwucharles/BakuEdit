import { create } from "zustand";
import { EngineError, call } from "@/lib/engine";

export type JobState = "queued" | "running" | "done" | "failed" | "cancelled";
export interface Job { id: number; kind: string; title: string; state: JobState; progress: number | null; detail: string; elapsed: number; error: string | null; result: unknown; log: string[] }

interface Jobs { list: Job[]; open: boolean }
export const useJobs = create<Jobs>(() => ({ list: [], open: false }));
export const active = (j: Job) => j.state === "queued" || j.state === "running";

const waiting = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
let timer: ReturnType<typeof setTimeout> | undefined;

/** Asks for the state of the jobs while there are any. */
export async function poll(): Promise<void> {
  clearTimeout(timer);
  timer = undefined;
  let list: Job[];
  try {
    list = await call<Job[]>("jobs");
  } catch {
    timer = setTimeout(() => void poll(), 2000);
    return;
  }
  useJobs.setState({ list });
  for (const j of list) {
    const w = waiting.get(j.id);
    if (!w || active(j)) continue;
    waiting.delete(j.id);
    if (j.state === "done") w.resolve(j.result);
    else w.reject(new EngineError(j.state === "cancelled" ? "cancelled" : "failed", j.error ?? "Cancelled"));
  }
  if (list.some(active) || waiting.size) timer = setTimeout(() => void poll(), 250);
}
/** Starts a job and waits for its result. `began` gets the identifier, to show progress or to cancel. */
export async function job<T>(cmd: string, args: object = {}, began?: (id: number) => void): Promise<T> {
  const id = await call<number>(cmd, args);
  began?.(id);
  const r = new Promise<T>((resolve, reject) => waiting.set(id, { resolve: resolve as (v: unknown) => void, reject }));
  void poll();
  return r;
}
export const cancelJob = async (id: number) => {
  await call("jobCancel", { id });
  await poll();
};
export const clearJobs = async (id?: number) => {
  await call("jobClear", { id: id ?? null });
  await poll();
};
export const isCancelled = (e: unknown) => e instanceof EngineError && e.kind === "cancelled";
