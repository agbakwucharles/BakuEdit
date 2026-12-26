/**
 * Dragging inside the window, with pointer events. The drag and drop of the browser is not used, because the desktop
 * window needs it to receive files with their paths from other programs.
 */
import { create } from "zustand";

export type Dragged =
  | { kind: "media"; ids: string[] }
  | { kind: "asset"; id: string }
  | { kind: "text" | "animation" | "transition" | "effect" | "filter" | "shape" | "sticker" | "preset" | "layer"; id: string };
export interface Zone {
  /** Returns whether it would take this here, and shows where. */
  over: (d: Dragged, x: number, y: number) => boolean;
  drop: (d: Dragged, x: number, y: number) => void;
  leave: () => void;
}
interface Drag { what: Dragged | null; label: string; x: number; y: number; ok: boolean }
export const useDrag = create<Drag>(() => ({ what: null, label: "", x: 0, y: 0, ok: false }));

const zones = new Map<Element, Zone>();
export const zone = (el: HTMLElement | null, z: Zone): (() => void) => {
  if (!el) return () => undefined;
  zones.set(el, z);
  return () => void zones.delete(el);
};
function at(x: number, y: number): Zone | undefined {
  let el = document.elementFromPoint(x, y);
  while (el) {
    const z = zones.get(el);
    if (z) return z;
    el = el.parentElement;
  }
  return undefined;
}

/** For `onPointerDown`. The drag begins after a few pixels, so that clicks still work. */
export function startDrag(e: React.PointerEvent, what: Dragged, label: string): void {
  if (e.button !== 0) return;
  const [x0, y0] = [e.clientX, e.clientY];
  let on = false;
  let last: Zone | undefined;
  const move = (m: PointerEvent) => {
    if (!on && Math.hypot(m.clientX - x0, m.clientY - y0) < 5) return;
    on = true;
    const z = at(m.clientX, m.clientY);
    if (last !== z) last?.leave();
    last = z;
    useDrag.setState({ what, label, x: m.clientX, y: m.clientY, ok: z?.over(what, m.clientX, m.clientY) ?? false });
  };
  const finish = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", finish);
    window.removeEventListener("keydown", key, true);
    last?.leave();
    useDrag.setState({ what: null, ok: false });
  };
  const up = (m: PointerEvent) => {
    const { ok } = useDrag.getState();
    const z = at(m.clientX, m.clientY);
    finish();
    if (on && ok) z?.drop(what, m.clientX, m.clientY);
    // The click that follows a drag would select or open something.
    if (!on) return;
    const swallow = (c: MouseEvent) => c.stopPropagation();
    window.addEventListener("click", swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", swallow, true), 0);
  };
  const key = (k: KeyboardEvent) => {
    if (k.key !== "Escape") return;
    k.stopPropagation();
    finish();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", finish);
  window.addEventListener("keydown", key, true);
}

/** Follows the pointer until it is released. `move` gets the distance from the start. */
export function track(e: React.PointerEvent, move: (dx: number, dy: number, m: PointerEvent) => void, done?: (moved: boolean) => void): void {
  if (e.button !== 0) return;
  e.preventDefault();
  e.stopPropagation();
  const [x0, y0] = [e.clientX, e.clientY];
  let moved = false;
  const m = (p: PointerEvent) => {
    const [dx, dy] = [p.clientX - x0, p.clientY - y0];
    if (!moved && Math.hypot(dx, dy) < 3) return;
    moved = true;
    move(dx, dy, p);
  };
  const up = () => {
    window.removeEventListener("pointermove", m);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", up);
    done?.(moved);
  };
  window.addEventListener("pointermove", m);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", up);
}
