import { AudioLines, Blend, Captions, Film, LayoutTemplate, Package, Palette, Shapes, Sparkles, Sticker, Type, UserRound, Wand2 } from "lucide-react";
import { AudioPanel } from "@/features/browser/AudioPanel";
import { MediaPanel } from "@/features/browser/MediaPanel";
import { PacksPanel } from "@/features/browser/PacksPanel";
import { PresetPanel, ShapesPanel, StickersPanel, UserPresets } from "@/features/browser/Presets";
import { CaptionsPanel } from "@/features/captions/Captions";
import { TemplatePanel } from "@/features/templates/Templates";
import { cn } from "@/lib/utils";
import { hush } from "@/stores/library";
import { type Section, useUi } from "@/stores/ui";

export const SECTIONS: { id: Section; name: string; icon: typeof Film; panel: React.ReactNode }[] = [
  { id: "media", name: "Media", icon: Film, panel: <MediaPanel /> },
  { id: "audio", name: "Sounds", icon: AudioLines, panel: <AudioPanel /> },
  { id: "text", name: "Text", icon: Type, panel: <PresetPanel key="text" kind="text" /> },
  { id: "captions", name: "Captions", icon: Captions, panel: <CaptionsPanel /> },
  { id: "transitions", name: "Transitions", icon: Blend, panel: <PresetPanel key="transition" kind="transition" /> },
  { id: "animations", name: "Animations", icon: Sparkles, panel: <PresetPanel key="animation" kind="animation" /> },
  { id: "effects", name: "Effects", icon: Wand2, panel: <PresetPanel key="effect" kind="effect" /> },
  { id: "filters", name: "Filters", icon: Palette, panel: <PresetPanel key="filter" kind="filter" /> },
  { id: "shapes", name: "Shapes", icon: Shapes, panel: <ShapesPanel /> },
  { id: "stickers", name: "Stickers", icon: Sticker, panel: <StickersPanel /> },
  { id: "templates", name: "Templates", icon: LayoutTemplate, panel: <TemplatePanel /> },
  { id: "presets", name: "Yours", icon: UserRound, panel: <UserPresets /> },
  { id: "packs", name: "Packs", icon: Package, panel: <PacksPanel /> },
];
export function Browser() {
  const section = useUi((s) => s.section);
  const now = SECTIONS.find((s) => s.id === section) ?? SECTIONS[0]!;
  const go = (id: Section) => (hush(), useUi.setState({ section: id }));
  const keys = (e: React.KeyboardEvent) => {
    const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const next = SECTIONS[(SECTIONS.indexOf(now) + d + SECTIONS.length) % SECTIONS.length]!;
    go(next.id);
    document.getElementById(`section-${next.id}`)?.focus();
  };
  return (
    <div className="flex h-full min-w-0 bg-surface">
      <div role="tablist" aria-label="Library" aria-orientation="vertical" onKeyDown={keys} className="flex w-17 shrink-0 flex-col overflow-y-auto border-r bg-background py-1 [scrollbar-width:none]">
        {SECTIONS.map(({ id, name, icon: Icon }) => (
          <button key={id} id={`section-${id}`} type="button" role="tab" aria-selected={id === now.id} aria-controls="library" tabIndex={id === now.id ? 0 : -1} onClick={() => go(id)} className={cn("flex max-h-11.5 min-h-9.5 flex-1 flex-col items-center justify-center gap-0.5 border-l-2 border-transparent text-[10px] text-muted hover:text-foreground", id === now.id && "border-accent bg-surface text-foreground")}>
            <Icon className="size-4" aria-hidden />
            {name}
          </button>
        ))}
      </div>
      <div id="library" role="tabpanel" aria-labelledby={`section-${now.id}`} className="flex min-w-0 flex-1 flex-col">{now.panel}</div>
    </div>
  );
}
