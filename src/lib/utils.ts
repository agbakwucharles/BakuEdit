import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export const cn = (...c: ClassValue[]) => twMerge(clsx(c));
export const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
export const uid = () => crypto.randomUUID().replaceAll("-", "").slice(0, 16);
export const round = (v: number, digits = 3) => Number(v.toFixed(digits));
export function bytes(n: number): string {
  if (n < 1000) return `${n} B`;
  const u = ["kB", "MB", "GB", "TB"];
  let i = -1;
  do {
    n /= 1000;
    i++;
  } while (n >= 1000 && i < 3);
  return `${n.toFixed(n < 10 ? 1 : 0)} ${u[i]}`;
}
export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
export const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;
export const folderOf = (p: string) => p.slice(0, Math.max(0, p.length - fileName(p).length - 1));
export const extension = (p: string) => (/\.([^.\\/]+)$/.exec(p)?.[1] ?? "").toLowerCase();
export const joinPath = (folder: string, name: string) => folder.replace(/[\\/]$/, "") + (folder.includes("\\") && !folder.includes("/") ? "\\" : "/") + name;
export const message = (e: unknown) => (typeof e === "object" && e && "message" in e ? String((e as { message: unknown }).message) : String(e));
export const isMac = navigator.platform.startsWith("Mac");
/** Removes what the file systems of the supported computers do not accept. */
// eslint-disable-next-line no-control-regex
export const safeName = (s: string) => s.replace(/[\u0000-\u001f/\\:*?"<>|]/g, "-").replace(/^[. ]+|[. ]+$/g, "").slice(0, 80) || "Untitled";
