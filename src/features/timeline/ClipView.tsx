import { Link2, Snowflake, TriangleAlert, Undo2 } from "lucide-react";
import { memo, useEffect, useRef } from "react";
import { drawStrip, drawWave } from "@/features/timeline/draw";
import { transitionDef } from "@/animations/presets";
import { useStrip, useThumb, useWave } from "@/lib/media";
import { clock, seconds } from "@/lib/time";
import { cn } from "@/lib/utils";
import { useSettings } from "@/stores/settings";
import { toPx } from "@/stores/ui";
import type { Clip, Media, Track } from "@/types/project";

export type Grip = "move" | "start" | "end" | "fadeIn" | "fadeOut" | "transition";
interface Props {
  clip: Clip;
  track: Track;
  media?: Media;
  zoom: number;
  height: number;
  /** Visible range of the lane in pixels, in coarse steps */
  from: number;
  to: number;
  selected: boolean;
  missing: boolean;
  first: boolean;
  grab: (e: React.PointerEvent, id: string, grip: Grip) => void;
  press: (e: React.KeyboardEvent, id: string) => void;
}
const COLORS: Record<string, string> = { video: "var(--clip-video)", audio: "var(--clip-audio)", text: "var(--clip-text)", caption: "var(--clip-caption)", overlay: "var(--clip-overlay)", adjustment: "var(--clip-adjustment)" };

export const ClipView = memo(function ClipView({ clip: c, track, media, zoom, height, from, to, selected, missing, first, grab, press }: Props) {
  const x = toPx(c.start, zoom);
  const w = Math.max(2, toPx(c.duration, zoom));
  const [a, b] = [Math.max(0, from - x), Math.min(w, to - x)];
  const sound = track.kind === "audio" || (!!media?.hasAudio && !c.audio.muted);
  const picture = track.kind !== "audio" && !!media?.hasVideo;
  const wavy = sound && height >= 44 ? (picture ? 16 : height - 20) : sound && !picture ? height - 4 : 0;
  const color = c.kind === "sequence" ? "var(--clip-sequence)" : c.kind === "solid" ? (c.color ?? "#000") : COLORS[track.kind];
  const span = Math.max(0, b - a);
  const tr = c.transitionIn;
  const label = `${c.name}, ${track.name}, from ${clock(seconds(c.start), 1)}, ${clock(seconds(c.duration), 1)} long${c.disabled ? ", off" : ""}${missing ? ", file missing" : ""}`;
  return (
    <div
      role="button"
      aria-label={label}
      aria-pressed={selected}
      tabIndex={first ? 0 : -1}
      data-clip={c.id}
      onPointerDown={(e) => grab(e, c.id, "move")}
      onKeyDown={(e) => press(e, c.id)}
      className={cn("group absolute top-px overflow-hidden rounded-[4px] border text-(--clip-text-color) focus-visible:outline-1 focus-visible:-outline-offset-4 focus-visible:outline-(--clip-text-color) focus-visible:outline-dashed", selected ? "z-10 border-accent ring-1 ring-accent" : "border-black/40", c.disabled && "opacity-40", track.locked && "saturate-50")}
      style={{ left: x, width: w, height: height - 2, background: color }}
    >
      {span > 0 && picture && <Pictures clip={c} media={media} zoom={zoom} from={a} w={span} h={height - 2 - (wavy ? wavy : 0)} />}
      {span > 0 && wavy > 0 && <Wave clip={c} media={media} zoom={zoom} from={a} w={span} h={wavy} />}
      {w > 24 && (
        <div className="pointer-events-none absolute inset-x-0 top-0 flex h-4 items-center gap-1 overflow-hidden bg-(--clip-shade,transparent) px-1.5 text-[11px] leading-4 whitespace-nowrap" style={{ paddingLeft: Math.max(6, a + 6) }}>
          {missing && <TriangleAlert className="size-3 shrink-0 text-bad" aria-hidden />}
          {c.link && <Link2 className="size-3 shrink-0 opacity-70" aria-hidden />}
          {c.freeze && <Snowflake className="size-3 shrink-0" aria-hidden />}
          {c.reversed && <Undo2 className="size-3 shrink-0" aria-hidden />}
          <span className={cn("truncate rounded-[3px]", picture && "bg-black/55 px-1 text-white")}>
            {c.kind === "text" || c.kind === "caption" ? c.text?.content.replaceAll("\n", " ") : c.name}
            {(c.speed !== 1 || c.ramp) && !c.freeze && <span className="ml-1 opacity-80">{c.ramp ? "ramp" : `${Math.round(c.speed * 100)} %`}</span>}
          </span>
        </div>
      )}
      <Keys clip={c} zoom={zoom} />
      {sound && c.audio.fadeIn > 0 && <Fade w={toPx(c.audio.fadeIn, zoom)} side="left" />}
      {sound && c.audio.fadeOut > 0 && <Fade w={toPx(c.audio.fadeOut, zoom)} side="right" />}
      {tr && (
        <div
          onPointerDown={(e) => grab(e, c.id, "transition")}
          title={`Transition: ${transitionDef(tr.kind)?.name ?? tr.kind}`}
          className="absolute top-0 left-0 z-10 h-full border-r border-white/60 bg-linear-to-r from-accent-solid/75 to-transparent"
          style={{ width: Math.max(6, Math.min(w, toPx(tr.duration / 2, zoom))) }}
        />
      )}
      {c.transitionOut && <div className="pointer-events-none absolute top-0 right-0 h-full border-l border-white/60 bg-linear-to-l from-accent-solid/75 to-transparent" style={{ width: Math.max(6, Math.min(w, toPx(c.transitionOut.duration, zoom))) }} />}
      {!track.locked && w > 14 && (
        <>
          <div onPointerDown={(e) => grab(e, c.id, "start")} className="absolute inset-y-0 left-0 z-20 w-1.5 cursor-ew-resize hover:bg-white/60" />
          <div onPointerDown={(e) => grab(e, c.id, "end")} className="absolute inset-y-0 right-0 z-20 w-1.5 cursor-ew-resize hover:bg-white/60" />
          {sound && w > 40 && (
            <>
              <div onPointerDown={(e) => grab(e, c.id, "fadeIn")} title="Fade in" className="absolute top-0.5 z-20 size-2.5 cursor-ew-resize rounded-full border border-black/50 bg-white opacity-0 group-hover:opacity-90" style={{ left: Math.max(7, toPx(c.audio.fadeIn, zoom) - 5) }} />
              <div onPointerDown={(e) => grab(e, c.id, "fadeOut")} title="Fade out" className="absolute top-0.5 z-20 size-2.5 cursor-ew-resize rounded-full border border-black/50 bg-white opacity-0 group-hover:opacity-90" style={{ right: Math.max(7, toPx(c.audio.fadeOut, zoom) - 5) }} />
            </>
          )}
        </>
      )}
    </div>
  );
});

function Fade({ w, side }: { w: number; side: "left" | "right" }) {
  return (
    <svg className="pointer-events-none absolute inset-y-0 h-full" style={{ width: Math.max(1, w), [side]: 0 }} viewBox="0 0 10 10" preserveAspectRatio="none" aria-hidden>
      <path d={side === "left" ? "M0 0 H10 L0 10 Z" : "M10 0 H0 L10 10 Z"} fill="rgb(0 0 0 / 0.45)" />
    </svg>
  );
}
function Keys({ clip, zoom }: { clip: Clip; zoom: number }) {
  const all = new Set(Object.values(clip.keyframes ?? {}).flatMap((l) => l.map((k) => k.t)));
  if (!all.size || all.size > 400) return null;
  return [...all].filter((t) => t >= 0 && t <= clip.duration).map((t) => <i key={t} className="pointer-events-none absolute bottom-0.5 size-1.5 rotate-45 border border-black/50 bg-warn" style={{ left: toPx(t, zoom) - 3 }} />);
}
type Part = { clip: Clip; media: Media | undefined; zoom: number; from: number; w: number; h: number };
function Pictures({ clip, media, zoom, from, w, h }: Part) {
  const ref = useRef<HTMLCanvasElement>(null);
  const strip = useStrip(media).value;
  const thumb = useThumb(media?.kind === "video" ? undefined : media).value;
  useEffect(() => {
    if (ref.current && strip) drawStrip(ref.current, strip, clip, zoom, from, w, h);
  }, [strip, clip, zoom, from, w, h]);
  if (media?.kind !== "video") return thumb ? <div className="pointer-events-none absolute top-0 bg-left bg-repeat-x opacity-90" style={{ left: from, width: w, height: h, backgroundImage: `url(${thumb})`, backgroundSize: "auto 100%", backgroundPositionX: -from % 200 }} /> : null;
  return <canvas ref={ref} className="pointer-events-none absolute top-0" style={{ left: from, width: w, height: h }} />;
}
function Wave({ clip, media, zoom, from, w, h }: Part) {
  const ref = useRef<HTMLCanvasElement>(null);
  const wave = useWave(media).value;
  const theme = useSettings((s) => s.theme);
  useEffect(() => {
    if (ref.current && wave) drawWave(ref.current, wave, clip, zoom, from, w, h, getComputedStyle(ref.current).getPropertyValue("--wave"));
  }, [wave, clip, zoom, from, w, h, theme]);
  return <canvas ref={ref} className="pointer-events-none absolute bottom-0 bg-black/15" style={{ left: from, width: w, height: h }} />;
}
