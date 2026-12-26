import { AlignCenterHorizontal, AlignCenterVertical, AlignEndHorizontal, AlignEndVertical, AlignStartHorizontal, AlignStartVertical, Crosshair, FlipHorizontal, FlipVertical, Pipette, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, Checkbox, IconButton, Select } from "@/components/ui";
import { Color, Group, inside, Line, Plain, Reset, useFocus, Value } from "@/features/inspector/controls";
import { bytes, call } from "@/lib/engine";
import { track } from "@/lib/drag";
import { useThumb } from "@/lib/media";
import { pointInSource } from "@/lib/place";
import { dropKeys, flatten, putKey, read } from "@/lib/props";
import { cutScenes, follow, layersBeside, reframe, removeBackground, stabilize } from "@/lib/tools";
import { clamp, cn, round, uid } from "@/lib/utils";
import { usePlayer } from "@/stores/player";
import { change, current, edit, select, settle, synced, useProject } from "@/stores/project";
import { attempt, report, toast } from "@/stores/toasts";
import { openSettings, useUi } from "@/stores/ui";
import * as ops from "@/timeline/ops";
import { BLENDS, type Clip, type Fit, type Mask, TRANSFORM } from "@/types/project";
import type { Model } from "@/features/captions/Captions";

const BLEND: Record<string, string> = { normal: "Normal", multiply: "Multiply", screen: "Screen", overlay: "Overlay", darken: "Darken", lighten: "Lighten", colorDodge: "Color dodge", colorBurn: "Color burn", hardLight: "Hard light", softLight: "Soft light", difference: "Difference", exclusion: "Exclusion", add: "Add", subtract: "Subtract" };
const FITS: { value: Fit; label: string }[] = [{ value: "contain", label: "Whole picture" }, { value: "cover", label: "Fill the canvas" }, { value: "stretch", label: "Stretch" }, { value: "none", label: "Original size" }];
const POSITION = ["x", "y", "scale", "scaleX", "scaleY", "rotation", "anchorX", "anchorY"];

/** Splits of the canvas and pictures in the picture: each entry is one frame as shares of the canvas. */
type Cell = [x: number, y: number, w: number, h: number];
const LAYOUTS: { name: string; cells: Cell[] }[] = [
  { name: "Left and right", cells: [[0, 0, 0.5, 1], [0.5, 0, 0.5, 1]] },
  { name: "Top and bottom", cells: [[0, 0, 1, 0.5], [0, 0.5, 1, 0.5]] },
  { name: "Three columns", cells: [[0, 0, 1 / 3, 1], [1 / 3, 0, 1 / 3, 1], [2 / 3, 0, 1 / 3, 1]] },
  { name: "Three rows", cells: [[0, 0, 1, 1 / 3], [0, 1 / 3, 1, 1 / 3], [0, 2 / 3, 1, 1 / 3]] },
  { name: "Grid of four", cells: [[0, 0, 0.5, 0.5], [0.5, 0, 0.5, 0.5], [0, 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]] },
  { name: "One large, two small", cells: [[0, 0, 2 / 3, 1], [2 / 3, 0, 1 / 3, 0.5], [2 / 3, 0.5, 1 / 3, 0.5]] },
  { name: "Small picture, bottom right", cells: [[0.66, 0.66, 0.3, 0.3]] },
  { name: "Small picture, top right", cells: [[0.66, 0.04, 0.3, 0.3]] },
  { name: "Small picture, bottom left", cells: [[0.04, 0.66, 0.3, 0.3]] },
  { name: "Small picture, top left", cells: [[0.04, 0.04, 0.3, 0.3]] },
];
/** Fills a frame completely: the picture is scaled to cover it, and what stands out is cropped. */
function intoCell(c: Clip, size: { w: number; h: number }, canvas: { width: number; height: number }, [x, y, w, h]: Cell): void {
  for (const p of [...POSITION, "cropL", "cropT", "cropR", "cropB"]) dropKeys(c, p);
  const [cw, ch] = [w * canvas.width, h * canvas.height];
  const fit = Math.min(canvas.width / size.w, canvas.height / size.h);
  const cover = Math.max(cw / size.w, ch / size.h);
  const [cropX, cropY] = [Math.max(0, (1 - cw / (size.w * cover)) / 2), Math.max(0, (1 - ch / (size.h * cover)) / 2)];
  Object.assign(c.transform, TRANSFORM, { flipH: c.transform.flipH, flipV: c.transform.flipV, opacity: c.transform.opacity, x: x + w / 2 - 0.5, y: y + h / 2 - 0.5, scale: cover / fit, cropL: cropX, cropR: cropX, cropT: cropY, cropB: cropY });
}
function Layouts() {
  const selection = useProject((s) => s.selection);
  const put = (cells: Cell[]) => {
    const { settings } = current();
    const s = ops.sequence(current(), useProject.getState().seq);
    // From the top layer down, so that the frames follow the tracks that one sees.
    const list = [...s.tracks].reverse().flatMap((t) => t.clips).filter((c) => selection.includes(c.id) && c.kind !== "adjustment" && c.kind !== "text");
    const pictures = list.filter((c) => ops.mediaOf(current(), c)?.hasVideo ?? true);
    if (pictures.length < cells.length) toast(`This arrangement has ${cells.length} frames. Select that many clips on different tracks to fill all of them.`, "info");
    edit("Arrange", (p, seq) => pictures.slice(0, cells.length).reduce((q, c, i) => ops.update(q, seq, [c.id], (d) => {
      const m = ops.mediaOf(q, d);
      intoCell(d, m?.width ? { w: m.width, h: m.height } : { w: settings.width, h: settings.height }, settings, cells[i]!);
    }), p));
  };
  return (
    <div className="grid grid-cols-5 gap-1">
      {LAYOUTS.map((l) => (
        <IconButton key={l.name} label={l.name} className="h-9 w-full border-border" onClick={() => put(l.cells)}>
          <svg viewBox="0 0 32 18" className="!h-4.5 !w-8" aria-hidden>
            <rect width={32} height={18} fill="var(--raised)" />
            {l.cells.map((c, i) => <rect key={i} x={c[0] * 32 + 0.5} y={c[1] * 18 + 0.5} width={c[2] * 32 - 1} height={c[3] * 18 - 1} fill="var(--strong)" />)}
          </svg>
        </IconButton>
      ))}
    </div>
  );
}

const percent = { by: 100, unit: "%", digits: 1 };
export function PictureTab() {
  const { clip, media, project } = useFocus();
  const f = clip.transform;
  const set = (label: string, v: Partial<Clip["transform"]>) => change(label, (c) => void Object.assign(c.transform, v));
  const layer = clip.kind !== "adjustment";
  /** Moves the layer to an edge. The frame on the canvas is known to the engine. */
  const align = (x?: -1 | 0 | 1, y?: -1 | 0 | 1) => attempt(async () => {
    await synced();
    const t = usePlayer.getState().time;
    const b = (await call<{ clip: string; corners: [number, number][] }[]>("boxes", { time: t })).find((q) => q.clip === clip.id);
    if (!b) return toast("Move the playhead onto the clip first.", "warn");
    const range = (i: 0 | 1) => [Math.min(...b.corners.map((c) => c[i])), Math.max(...b.corners.map((c) => c[i]))] as const;
    const by = (i: 0 | 1, a: -1 | 0 | 1) => (a < 0 ? -range(i)[0] : a > 0 ? 1 - range(i)[1] : 0.5 - (range(i)[0] + range(i)[1]) / 2);
    change("Align", (c) => {
      if (c.id !== clip.id) return;
      for (const [k, i, a] of [["x", 0, x], ["y", 1, y]] as const) {
        if (a === undefined) continue;
        const v = read(c, k, inside(c, t)) + by(i, a);
        if (c.keyframes?.[k]) flatten(c, k, inside(c, t));
        c.transform[k] = v;
      }
    });
  });
  return (
    <>
      {layer && (
        <Group title="Position and size" action={<Reset label="Reset position and size" paths={POSITION} run={(c) => Object.assign(c.transform, { ...TRANSFORM, opacity: c.transform.opacity, fit: c.transform.fit, cropL: c.transform.cropL, cropT: c.transform.cropT, cropR: c.transform.cropR, cropB: c.transform.cropB, corners: c.transform.corners })} />}>
          <Value path="x" label="Horizontal" scale={{ min: -1, max: 1, neutral: 0, by: project.settings.width, unit: "px", hard: [-10, 10] }} />
          <Value path="y" label="Vertical" scale={{ min: -1, max: 1, neutral: 0, by: project.settings.height, unit: "px", hard: [-10, 10] }} />
          <Value path="scale" scale={{ min: 0, max: 4, step: 0.01, neutral: 1, hard: [0, 50], ...percent }} />
          <Value path="scaleX" scale={{ min: 0, max: 4, step: 0.01, neutral: 1, hard: [0, 50], ...percent }} />
          <Value path="scaleY" scale={{ min: 0, max: 4, step: 0.01, neutral: 1, hard: [0, 50], ...percent }} />
          <Value path="rotation" scale={{ min: -180, max: 180, step: 1, neutral: 0, unit: "°", digits: 1, hard: [-36000, 36000] }} />
          <Value path="anchorX" scale={{ min: 0, max: 1, step: 0.01, neutral: 0.5, ...percent }} />
          <Value path="anchorY" scale={{ min: 0, max: 1, step: 0.01, neutral: 0.5, ...percent }} />
          <div className="flex items-center justify-between">
            <span className="flex" role="group" aria-label="Align on the canvas">
              <IconButton label="Left" onClick={() => align(-1)}><AlignStartVertical /></IconButton>
              <IconButton label="Center" onClick={() => align(0)}><AlignCenterVertical /></IconButton>
              <IconButton label="Right" onClick={() => align(1)}><AlignEndVertical /></IconButton>
              <IconButton label="Top" onClick={() => align(undefined, -1)}><AlignStartHorizontal /></IconButton>
              <IconButton label="Middle" onClick={() => align(undefined, 0)}><AlignCenterHorizontal /></IconButton>
              <IconButton label="Bottom" onClick={() => align(undefined, 1)}><AlignEndHorizontal /></IconButton>
            </span>
            <span className="flex">
              <IconButton label="Mirror left and right" aria-pressed={f.flipH} onClick={() => set("Mirror", { flipH: !f.flipH })}><FlipHorizontal /></IconButton>
              <IconButton label="Mirror top and bottom" aria-pressed={f.flipV} onClick={() => set("Mirror", { flipV: !f.flipV })}><FlipVertical /></IconButton>
            </span>
          </div>
          {(clip.kind === "media" || clip.kind === "sequence") && <Line label="Fit"><Select label="Fit" className="flex-1" value={f.fit} onChange={(v) => set("Fit", { fit: v as Fit })} options={FITS} /></Line>}
        </Group>
      )}
      <Group title="Blending">
        <Value path="opacity" scale={{ min: 0, max: 1, step: 0.01, neutral: 1, ...percent }} />
        {layer && <Line label="Mode"><Select label="Blend mode" className="flex-1" value={clip.blend} onChange={(v) => change("Blend mode", (c) => void (c.blend = BLENDS.find((b) => b === v) ?? "normal"))} options={BLENDS.map((b) => ({ value: b, label: BLEND[b]! }))} /></Line>}
        {layer && <Value path="blur" scale={{ min: 0, max: 100, step: 0.5, neutral: 0, digits: 1 }} />}
      </Group>
      {(clip.kind === "media" || clip.kind === "sequence") && (
        <>
          <Group title="Crop" open={f.cropL + f.cropT + f.cropR + f.cropB > 0} action={<Reset label="Reset the crop" paths={["cropL", "cropT", "cropR", "cropB"]} run={(c) => Object.assign(c.transform, { cropL: 0, cropT: 0, cropR: 0, cropB: 0 })} />}>
            {["cropL", "cropT", "cropR", "cropB"].map((p) => <Value key={p} path={p} scale={{ min: 0, max: 1, step: 0.005, neutral: 0, ...percent }} />)}
          </Group>
          <Group title="Perspective" open={!!f.corners} action={<Reset label="Reset the corners" paths={[]} run={(c) => delete c.transform.corners} />}>
            <p className="text-xs text-faint">Choose “Corners” below the preview to drag them, or enter offsets here.</p>
            {["Top left", "Top right", "Bottom right", "Bottom left"].map((name, i) => (
              <div key={name} className="grid grid-cols-2 gap-2">
                {(["horizontal", "vertical"] as const).map((axis, j) => (
                  <Plain key={axis} label={j ? "" : name} value={f.corners?.[i * 2 + j] ?? 0} scale={{ min: -0.5, max: 0.5, step: 0.005, neutral: 0, hard: [-2, 2], by: 100, unit: "%" }} onChange={(v) => change("Perspective", (c) => {
                    const q = [...(c.transform.corners ?? Array(8).fill(0))] as number[];
                    q[i * 2 + j] = v;
                    if (q.some((x) => x !== 0)) c.transform.corners = q;
                    else delete c.transform.corners;
                  }, `corner ${i} ${j}`)} />
                ))}
              </div>
            ))}
          </Group>
          <Group title="Background behind the picture" open={!!clip.backdrop}>
            <Line label="Fill"><Select label="Background" className="flex-1" value={clip.backdrop?.kind ?? ""} onChange={(v) => change("Background", (c) => void (v ? (c.backdrop = { amount: 40, color: "#000000", ...c.backdrop, kind: v as "blur" }) : delete c.backdrop))} options={[{ value: "", label: "None" }, { value: "blur", label: "Blurred copy" }, { value: "color", label: "Color" }]} /></Line>
            {clip.backdrop?.kind === "blur" && <Plain label="Blur" value={clip.backdrop.amount} scale={{ min: 0, max: 100, neutral: 40 }} onChange={(v) => change("Background", (c) => void (c.backdrop && (c.backdrop.amount = v)), "backdrop")} />}
            {clip.backdrop?.kind === "color" && <Line label="Color"><Color label="Background color" value={clip.backdrop.color} onChange={(v) => change("Background", (c) => void (c.backdrop && v && (c.backdrop.color = v)), "backdrop")} /></Line>}
          </Group>
          <Group title="Split screen and picture in picture" open={false}><Layouts /></Group>
        </>
      )}
      <Masks />
      {media?.hasVideo && media.kind !== "svg" && (
        <>
          <Key />
          <Cutout />
          <Tools />
        </>
      )}
    </>
  );
}

// Masks

const MASKS = [{ value: "rectangle", label: "Rectangle" }, { value: "ellipse", label: "Ellipse" }, { value: "polygon", label: "Polygon" }];
const BOX: [number, number][] = [[0.3, 0.25], [0.7, 0.25], [0.75, 0.7], [0.25, 0.7]];
function Masks() {
  const { clip } = useFocus();
  const add = (kind: Mask["kind"]) => change("Add a mask", (c) => void (c.masks = [...(c.masks ?? []), { id: uid(), kind, invert: false, feather: 0.02, x: 0.5, y: 0.5, w: 0.5, h: 0.5, rotation: 0, points: kind === "polygon" ? BOX : [] }]));
  return (
    <Group title="Masks" open={!!clip.masks?.length}>
      {clip.masks?.map((m, i) => <OneMask key={m.id} m={m} n={i + 1} />)}
      <div className="flex gap-1.5">{MASKS.map((k) => <Button key={k.value} size="sm" className="flex-1" onClick={() => add(k.value as Mask["kind"])}>{k.label}</Button>)}</div>
    </Group>
  );
}
function OneMask({ m, n }: { m: Mask; n: number }) {
  const { clip } = useFocus();
  const put = (label: string, v: Partial<Mask>, merge?: string) => change(label, (c) => void (c.masks = c.masks?.map((x) => (x.id === m.id ? { ...x, ...v } : x))), merge);
  const share = { min: 0, max: 1, step: 0.005, by: 100, unit: "%", digits: 1, hard: [-2, 3] as [number, number] };
  return (
    <div className="rounded border p-2">
      <div className="mb-1 flex items-center gap-2">
        <span className="flex-1 font-medium">{MASKS.find((k) => k.value === m.kind)?.label} {n}</span>
        <Checkbox checked={m.invert} onCheckedChange={(v) => put("Invert the mask", { invert: v === true })}>Invert</Checkbox>
        <IconButton label={`Delete mask ${n}`} size="tiny" onClick={() => change("Delete the mask", (c) => {
          for (const p of Object.keys(c.keyframes ?? {})) if (p.startsWith(`mask.${m.id}.`)) dropKeys(c, p);
          c.masks = c.masks?.filter((x) => x.id !== m.id);
          if (!c.masks?.length) delete c.masks;
        })}><Trash2 /></IconButton>
      </div>
      <Pad m={m} put={(v) => put("Mask", v, `mask ${m.id}`)} clip={clip} />
      {m.kind !== "polygon" && (["x", "y", "w", "h"] as const).map((k) => <Value key={k} path={`mask.${m.id}.${k}`} label={{ x: "Horizontal", y: "Vertical", w: "Width", h: "Height" }[k]} scale={share} />)}
      {m.kind !== "polygon" && <Value path={`mask.${m.id}.rotation`} label="Rotation" scale={{ min: -180, max: 180, step: 1, neutral: 0, unit: "°" }} />}
      <Value path={`mask.${m.id}.feather`} label="Soft edge" scale={{ min: 0, max: 0.5, step: 0.005, neutral: 0, by: 100, unit: "%", digits: 1 }} />
    </div>
  );
}
/** The mask over a small picture of the clip. Double-click adds a corner to a polygon, or removes one. */
function Pad({ m, put, clip }: { m: Mask; put: (v: Partial<Mask>) => void; clip: Clip }) {
  const { media, project } = useFocus();
  const { value } = useThumb(media);
  const ratio = media?.width ? media.width / media.height : project.settings.width / project.settings.height;
  const [w, h] = [240, 240 / ratio];
  const at = (e: { clientX: number; clientY: number }, el: Element): [number, number] => {
    const r = el.getBoundingClientRect();
    return [round((e.clientX - r.left) / r.width), round((e.clientY - r.top) / r.height)];
  };
  const drag = (e: React.PointerEvent<SVGElement>, move: (dx: number, dy: number) => void) => {
    const r = e.currentTarget.ownerSVGElement!.getBoundingClientRect();
    track(e, (dx, dy) => move(dx / r.width, dy / r.height), settle);
  };
  const pts = m.points;
  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      className="mb-1.5 w-full rounded border bg-[#08080a]"
      aria-hidden
      onDoubleClick={(e) => {
        if (m.kind !== "polygon" || e.target !== e.currentTarget && (e.target as Element).tagName !== "image" && (e.target as Element).tagName !== "polygon") return;
        const p = at(e, e.currentTarget);
        // The new corner goes into the nearest side.
        let [best, where] = [Infinity, pts.length];
        pts.forEach((a, i) => {
          const b = pts[(i + 1) % pts.length]!;
          const d = Math.hypot(a[0] - p[0], a[1] - p[1]) + Math.hypot(b[0] - p[0], b[1] - p[1]) - Math.hypot(a[0] - b[0], a[1] - b[1]);
          if (d < best) [best, where] = [d, i + 1];
        });
        put({ points: [...pts.slice(0, where), p, ...pts.slice(where)] });
      }}
    >
      {value && <image href={value} width={w} height={h} preserveAspectRatio="none" opacity={0.6} />}
      {m.kind === "polygon" ? (
        <>
          <polygon points={pts.map((p) => `${p[0] * w},${p[1] * h}`).join(" ")} fill="rgb(239 47 47 / 0.25)" stroke="var(--accent)" className="cursor-move" onPointerDown={(e) => drag(e, (dx, dy) => put({ points: pts.map((p) => [round(p[0] + dx), round(p[1] + dy)]) }))} />
          {pts.map((p, i) => <circle key={i} cx={p[0] * w} cy={p[1] * h} r={5} fill="#fff" stroke="var(--accent)" className="cursor-grab" onPointerDown={(e) => drag(e, (dx, dy) => put({ points: pts.map((q, j) => (j === i ? [round(q[0] + dx), round(q[1] + dy)] : q)) }))} onDoubleClick={(e) => (e.stopPropagation(), pts.length > 3 && put({ points: pts.filter((_, j) => j !== i) }))} />)}
        </>
      ) : (
        <Shape m={m} w={w} h={h} clip={clip} drag={drag} />
      )}
    </svg>
  );
}
function Shape({ m, w, h, clip, drag }: { m: Mask; w: number; h: number; clip: Clip; drag: (e: React.PointerEvent<SVGElement>, move: (dx: number, dy: number) => void) => void }) {
  const t = usePlayer((s) => (Object.keys(clip.keyframes ?? {}).some((k) => k.startsWith(`mask.${m.id}`)) ? inside(clip, s.time) : 0));
  const v = (k: string) => read(clip, `mask.${m.id}.${k}`, t);
  const [x, y, mw, mh, r] = [v("x"), v("y"), v("w"), v("h"), v("rotation")];
  const put = (o: Record<string, number>) => change("Mask", (c) => {
    for (const [k, n] of Object.entries(o)) {
      const q = c.masks?.find((z) => z.id === m.id);
      const path = `mask.${m.id}.${k}`;
      if (c.keyframes?.[path]) putKey(c, path, inside(c, usePlayer.getState().time), n);
      else if (q) q[k as "x"] = n;
    }
  }, `mask ${m.id}`);
  const common = { fill: "rgb(239 47 47 / 0.25)", stroke: "var(--accent)", className: "cursor-move", onPointerDown: (e: React.PointerEvent<SVGElement>) => drag(e, (dx, dy) => put({ x: round(x + dx), y: round(y + dy) })) };
  return (
    <g transform={`rotate(${r} ${x * w} ${y * h})`}>
      {m.kind === "ellipse" ? <ellipse cx={x * w} cy={y * h} rx={(mw * w) / 2} ry={(mh * h) / 2} {...common} /> : <rect x={(x - mw / 2) * w} y={(y - mh / 2) * h} width={mw * w} height={mh * h} {...common} />}
      <circle cx={(x + mw / 2) * w} cy={(y + mh / 2) * h} r={5} fill="#fff" stroke="var(--accent)" className="cursor-nwse-resize" onPointerDown={(e) => drag(e, (dx, dy) => put({ w: round(clamp(mw + 2 * dx, 0.01, 3)), h: round(clamp(mh + 2 * dy, 0.01, 3)) }))} />
    </g>
  );
}

// Keying and cutouts

function Key() {
  const { clip } = useFocus();
  const k = clip.chroma;
  const set = (v: Partial<NonNullable<Clip["chroma"]>>, merge?: string) => change("Green screen", (c) => void (c.chroma && Object.assign(c.chroma, v)), merge);
  /** Reads the color in the corners of the picture, where a backdrop usually shows. */
  const guess = () => attempt(async () => {
    const p = current();
    const t = usePlayer.getState().time;
    const alone = { ...clip, chroma: undefined, cutout: undefined, masks: undefined, grade: undefined, effects: undefined, keyframes: undefined, animations: {}, transitionIn: undefined, transitionOut: undefined, blend: "normal" as const, transform: { ...TRANSFORM, fit: "stretch" as const } };
    const png = await bytes("sheet", { project: { ...p, sequences: [{ id: p.root, name: "", tracks: [{ ...ops.newTrack("video", ""), clips: [alone] }] }, ...p.sequences.filter((s) => s.id !== p.root)] }, sequence: p.root, times: [clamp(t, clip.start, ops.end(clip) - 1)], width: 64, height: 36 });
    const img = await createImageBitmap(new Blob([png], { type: "image/png" }));
    const g = Object.assign(document.createElement("canvas"), { width: 64, height: 36 }).getContext("2d")!;
    g.drawImage(img, 0, 0);
    const sum = [0, 0, 0];
    const spots = [[2, 2], [61, 2], [2, 17], [61, 17], [32, 2]];
    for (const [x, y] of spots) g.getImageData(x!, y!, 1, 1).data.slice(0, 3).forEach((v, i) => (sum[i]! += v / spots.length));
    set({ color: `#${sum.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}` });
  });
  return (
    <Group title="Green screen" open={!!k} action={<Checkbox checked={!!k} aria-label="Use green screen" onCheckedChange={(on) => change("Green screen", (c) => void (on ? (c.chroma = { color: "#00b140", similarity: 0.35, smoothness: 0.1, spill: 0.5 }) : (delete c.chroma, dropKeys(c, "chroma.similarity"))))} />}>
      {k ? (
        <>
          <Line label="Color"><Color label="Color to remove" value={k.color} onChange={(v) => v && set({ color: v.slice(0, 7) }, "chroma")} /><IconButton label="Read the color from the edges of the picture" size="tiny" onClick={guess}><Pipette /></IconButton></Line>
          <Value path="chroma.similarity" label="Range" scale={{ min: 0, max: 1, step: 0.005, neutral: 0.35, ...percent }} />
          <Plain label="Soft edge" value={k.smoothness} scale={{ min: 0, max: 1, step: 0.005, neutral: 0.1, ...percent }} onChange={(v) => set({ smoothness: v }, "chroma s")} />
          <Plain label="Remove tint" value={k.spill} scale={{ min: 0, max: 1, step: 0.01, neutral: 0.5, ...percent }} onChange={(v) => set({ spill: v }, "chroma t")} />
        </>
      ) : <p className="text-xs text-faint">Makes one color of the picture transparent.</p>}
    </Group>
  );
}
export function useModels(purpose: string): Model[] | undefined {
  const [list, set] = useState<Model[]>();
  const modal = useUi((s) => s.modal);
  useEffect(() => {
    // Looks again after the settings were open.
    if (!modal) void call<Model[]>("models").then((l) => set(l.filter((m) => m.model.purpose === purpose)), report);
  }, [modal, purpose]);
  return list;
}
function Cutout() {
  const { clip } = useFocus();
  const models = useModels("cutout");
  const [busy, setBusy] = useState(false);
  const k = clip.cutout;
  const ready = models?.some((m) => m.installed);
  const set = (v: Partial<NonNullable<Clip["cutout"]>>, merge: string) => change("Cutout", (c) => void (c.cutout && Object.assign(c.cutout, v)), merge);
  return (
    <Group title="Remove the background" open={!!k}>
      {k && (
        <>
          <Plain label="Edge" value={k.grow} scale={{ min: -1, max: 1, step: 0.01, neutral: 0, digits: 2 }} onChange={(grow) => set({ grow }, "cut grow")} />
          <Plain label="Soft edge" value={k.feather} scale={{ min: 0, max: 1, step: 0.01, neutral: 0.1, digits: 2 }} onChange={(feather) => set({ feather }, "cut feather")} />
          <p className="text-xs text-faint">Put another clip on a track below, or choose a color under “Background behind the picture”.</p>
          <Button size="sm" onClick={() => change("Keep the background", (c) => void delete c.cutout)}>Bring the background back</Button>
        </>
      )}
      {models && !ready ? (
        <div className="text-xs text-muted">
          <p>Finds people and objects on this computer. For that, a model must be downloaded once.</p>
          <Button size="sm" className="mt-1.5" onClick={() => openSettings("models")}>Choose a model</Button>
        </div>
      ) : (
        !k && <Button size="sm" busy={busy} disabled={!ready} onClick={() => (setBusy(true), attempt(() => removeBackground(clip.id).finally(() => setBusy(false))))}>Find the subject</Button>
      )}
    </Group>
  );
}

function Tools() {
  const { clip, media, project } = useFocus();
  const region = useUi((s) => s.region);
  const [busy, setBusy] = useState<string | null>(null);
  const [strength, setStrength] = useState(0.5);
  const [scenes, setScenes] = useState(0.5);
  const [target, setTarget] = useState("mask");
  const run = (name: string, f: () => Promise<unknown>) => (setBusy(name), attempt(() => f().finally(() => setBusy(null))));
  const video = media!.kind === "video";
  const others = region ? layersBeside(clip.id) : [];
  const drawn = region && region.w > 0.005 && region.h > 0.005;
  const go = () => run("follow", async () => {
    if (!region) return;
    // The frame was drawn on the canvas, the search happens in the picture of the clip.
    const t = inside(clip, usePlayer.getState().time);
    const [ax, ay] = pointInSource(project, clip, media!, t, region.x - region.w / 2 - 0.5, region.y - region.h / 2 - 0.5);
    const [bx, by] = pointInSource(project, clip, media!, t, region.x + region.w / 2 - 0.5, region.y + region.h / 2 - 0.5);
    const [x0, x1, y0, y1] = [clamp(Math.min(ax, bx), 0, 1), clamp(Math.max(ax, bx), 0, 1), clamp(Math.min(ay, by), 0, 1), clamp(Math.max(ay, by), 0, 1)];
    useUi.setState({ region: null });
    if (x1 - x0 < 0.01 || y1 - y0 < 0.01) return toast("The frame lies outside of the picture.", "warn");
    await follow(clip.id, { x: (x0 + x1) / 2, y: (y0 + y1) / 2, w: x1 - x0, h: y1 - y0 }, target === "mask" ? "mask" : { clip: target });
    if (target !== "mask") select([target]);
  });
  return (
    <Group title="Automatic tools" open={false}>
      <p className="text-xs text-faint">Everything runs on this computer.</p>
      <Button size="sm" disabled={!!busy} busy={busy === "reframe"} onClick={() => run("reframe", () => reframe(clip.id))}>Fill the canvas and follow the subject</Button>
      {video && (
        <>
          <Plain label="Steadiness" value={strength} scale={{ min: 0.1, max: 1, step: 0.05, neutral: 0.5, by: 100, unit: "%" }} onChange={setStrength} />
          <Button size="sm" disabled={!!busy} busy={busy === "steady"} onClick={() => run("steady", () => stabilize(clip.id, strength))}>Steady a shaky video</Button>
          <Plain label="Sensitivity" value={scenes} scale={{ min: 0, max: 1, step: 0.05, neutral: 0.5, by: 100, unit: "%" }} onChange={setScenes} />
          <Button size="sm" disabled={!!busy} busy={busy === "scenes"} onClick={() => run("scenes", () => cutScenes(clip.id, scenes))}>Split where the scene changes</Button>
          <Button size="sm" disabled={!!busy} busy={busy === "follow"} aria-pressed={!!region} className={cn(region && "border-accent")} onClick={() => useUi.setState({ region: region ? null : { x: 0, y: 0, w: 0, h: 0 } })}><Crosshair />{region ? "Cancel" : "Follow something in the picture"}</Button>
          {region && (
            <div className="flex flex-col gap-1.5 rounded border p-2">
              <p className="text-xs text-muted">{drawn ? "Choose what follows it." : "Draw a frame around it in the preview."}</p>
              <Select label="What follows" value={target} onChange={setTarget} options={[{ value: "mask", label: "A mask of this clip" }, ...others.map((c) => ({ value: c.id, label: c.name || c.kind }))]} />
              {!others.length && <p className="text-xs text-faint">To attach a text or a picture, place it above this clip first.</p>}
              <Button size="sm" variant="primary" disabled={!drawn} onClick={go}>Follow</Button>
            </div>
          )}
        </>
      )}
    </Group>
  );
}
