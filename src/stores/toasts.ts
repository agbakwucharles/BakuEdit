import { create } from "zustand";
import { isCancelled } from "@/stores/jobs";
import { message, uid } from "@/lib/utils";

export interface Toast { id: string; tone: "info" | "ok" | "warn" | "bad"; text: string; action?: { label: string; run: () => void } }
export const useToasts = create<{ list: Toast[] }>(() => ({ list: [] }));

export const dismiss = (id: string) => useToasts.setState((s) => ({ list: s.list.filter((t) => t.id !== id) }));
export function toast(text: string, tone: Toast["tone"] = "info", action?: Toast["action"]): void {
  const t: Toast = { id: uid(), tone, text, action };
  useToasts.setState((s) => ({ list: [...s.list.filter((x) => x.text !== text), t].slice(-4) }));
  // Errors stay until someone has read them.
  if (tone !== "bad") setTimeout(() => dismiss(t.id), action ? 9000 : 4500);
}
/** Shows why something did not work. Cancelling is not a failure. */
export function report(e: unknown): void {
  if (!isCancelled(e)) toast(message(e), "bad");
}
/** Runs something and shows its error. */
export const attempt = (f: () => Promise<unknown>) => void f().catch(report);
