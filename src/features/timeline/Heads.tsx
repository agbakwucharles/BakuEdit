import { AudioLines, Captions, Eye, EyeOff, Headphones, Layers2, Lock, LockOpen, MoreVertical, SlidersHorizontal, Type, Video, Volume2, VolumeX } from "lucide-react";
import { useState } from "react";
import { ContextMenu, Menu } from "@/components/ui";
import { trackMenu } from "@/features/timeline/menus";
import { track as follow } from "@/lib/drag";
import { clamp, cn } from "@/lib/utils";
import { edit } from "@/stores/project";
import * as ops from "@/timeline/ops";
import type { Track } from "@/types/project";

const ICONS = { video: Video, audio: AudioLines, text: Type, caption: Captions, overlay: Layers2, adjustment: SlidersHorizontal };

function Toggle({ on, label, children, onClick }: { on: boolean; label: string; children: React.ReactNode; onClick: () => void }) {
  return (
    <button type="button" aria-pressed={on} aria-label={label} title={label} onClick={onClick} className={cn("flex size-5 shrink-0 items-center justify-center rounded hover:bg-raised [&_svg]:size-3.5", on ? "text-accent" : "text-faint")}>
      {children}
    </button>
  );
}
export function Head({ t, index, count, height }: { t: Track; index: number; count: number; height: number }) {
  const [naming, setNaming] = useState(false);
  const set = (label: string, v: Partial<Track>, merge?: string) => edit(label, (p, seq) => ops.setTrack(p, seq, t.id, v), { merge });
  const Icon = ICONS[t.kind];
  const resize = (e: React.PointerEvent) => {
    const key = `height${t.id}${e.timeStamp}`;
    follow(e, (_dx, dy) => void set("Track height", { height: Math.round(clamp(height + dy, 24, 240)) }, key));
  };
  const sound = t.kind === "audio" || t.kind === "video" || t.kind === "overlay";
  return (
    <ContextMenu items={() => trackMenu(t, index, count)}>
      <div className="group relative flex items-center gap-1 border-b bg-surface pr-0.5 pl-2" style={{ height }} data-head={t.id}>
        <Icon className="size-3.5 shrink-0 text-faint" aria-hidden />
        {naming ? (
          <input
            autoFocus
            aria-label="Name of the track"
            defaultValue={t.name}
            className="h-5 min-w-0 flex-1 rounded border bg-background px-1"
            onBlur={(e) => {
              setNaming(false);
              const name = e.currentTarget.value.trim();
              if (name && name !== t.name) set("Rename track", { name });
            }}
            onKeyDown={(e) => (e.key === "Enter" || e.key === "Escape") && (e.key === "Escape" && (e.currentTarget.value = t.name), e.currentTarget.blur())}
          />
        ) : (
          <button type="button" className="min-w-0 flex-1 truncate text-left text-xs" onDoubleClick={() => setNaming(true)} onKeyDown={(e) => e.key === "F2" && setNaming(true)} title={`${t.name} — double-click to rename`}>
            {t.name}
          </button>
        )}
        <Toggle on={t.locked} label={t.locked ? "Unlock the track" : "Lock the track"} onClick={() => set("Lock track", { locked: !t.locked })}>{t.locked ? <Lock /> : <LockOpen />}</Toggle>
        {t.kind !== "audio" && <Toggle on={t.hidden} label={t.hidden ? "Show the track" : "Hide the track"} onClick={() => set("Hide track", { hidden: !t.hidden })}>{t.hidden ? <EyeOff /> : <Eye />}</Toggle>}
        {sound && <Toggle on={t.muted} label={t.muted ? "Turn the sound on" : "Mute the track"} onClick={() => set("Mute track", { muted: !t.muted })}>{t.muted ? <VolumeX /> : <Volume2 />}</Toggle>}
        {sound && <Toggle on={t.solo} label={t.solo ? "End solo" : "Hear only this track"} onClick={() => set("Solo", { solo: !t.solo })}><Headphones /></Toggle>}
        <Menu trigger={<button type="button" aria-label={`More for ${t.name}`} className="flex size-5 shrink-0 items-center justify-center rounded text-faint hover:bg-raised [&_svg]:size-3.5"><MoreVertical /></button>} items={trackMenu(t, index, count)} />
        <div role="separator" aria-orientation="horizontal" aria-label={`Height of ${t.name}`} tabIndex={-1} onPointerDown={resize} className="absolute inset-x-0 -bottom-0.5 z-10 h-1 cursor-ns-resize hover:bg-accent/60" />
      </div>
    </ContextMenu>
  );
}
