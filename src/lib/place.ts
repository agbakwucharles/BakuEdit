/** Where a point of a layer lies on the canvas. The same rules as `crates/engine/src/scene/place.rs`, without corners. */
import { valueAt } from "@/animations/evaluate";
import type { Clip, Fit, Media, Project, Ticks } from "@/types/project";

export function natural(w: number, h: number, fit: Fit, cw: number, ch: number): [number, number] {
  if (fit === "stretch") return [cw, ch];
  const [a, b] = [cw / Math.max(1, w), ch / Math.max(1, h)];
  const k = fit === "contain" ? Math.min(a, b) : fit === "cover" ? Math.max(a, b) : 1;
  return [w * k, h * k];
}
/** `u` and `v` are shares of the source. The result is an offset from the center of the canvas, in shares of it. */
export function pointOnCanvas(p: Project, c: Clip, m: Pick<Media, "width" | "height">, t: Ticks, u: number, v: number): [number, number] {
  const { width: cw, height: ch } = p.settings;
  const f = c.transform;
  const get = (k: "x" | "y" | "scale" | "scaleX" | "scaleY" | "rotation" | "anchorX" | "anchorY") => valueAt(c, k, t, f[k]);
  const [w, h] = natural(m.width, m.height, f.fit, cw, ch);
  const s = get("scale");
  const [ax, ay] = [get("anchorX"), get("anchorY")];
  const x = ((f.flipH ? 1 - u : u) - ax) * w * s * get("scaleX");
  const y = ((f.flipV ? 1 - v : v) - ay) * h * s * get("scaleY");
  const r = (get("rotation") * Math.PI) / 180;
  return [get("x") + ((ax - 0.5) * w + x * Math.cos(r) - y * Math.sin(r)) / cw, get("y") + ((ay - 0.5) * h + x * Math.sin(r) + y * Math.cos(r)) / ch];
}
