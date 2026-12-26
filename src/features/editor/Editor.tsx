import { Mixer } from "@/features/audio/Mixer";
import { Browser } from "@/features/browser/Browser";
import { Toolbar } from "@/features/editor/Toolbar";
import { Inspector } from "@/features/inspector/Inspector";
import { Preview } from "@/features/preview/Preview";
import { Curves } from "@/features/timeline/Curves";
import { Timeline } from "@/features/timeline/Timeline";
import { track } from "@/lib/drag";
import { clamp, cn } from "@/lib/utils";
import { useProject } from "@/stores/project";
import { type Layout, setLayout, useUi } from "@/stores/ui";

const LIMITS = { left: [230, 620], right: [260, 560], bottom: [150, 700] } as const;
function Splitter({ of, label, sign }: { of: "left" | "right" | "bottom"; label: string; sign: 1 | -1 }) {
  const size = useUi((s) => s[of]);
  const [min, max] = LIMITS[of];
  const flat = of === "bottom";
  const set = (v: number) => setLayout({ [of]: Math.round(clamp(v, min, Math.min(max, (flat ? window.innerHeight : window.innerWidth) * 0.6))) } as Partial<Layout>);
  const down = (e: React.PointerEvent) => {
    const from = size;
    track(e, (dx, dy) => set(from + sign * (flat ? dy : dx)));
  };
  return (
    <div role="separator" aria-label={label} aria-orientation={flat ? "horizontal" : "vertical"} aria-valuenow={size} aria-valuemin={min} aria-valuemax={max} tabIndex={0} onPointerDown={down}
      onKeyDown={(e) => {
        const d = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key];
        if (!d) return;
        e.preventDefault();
        set(size + d * sign * 16);
      }}
      className={cn("relative z-20 shrink-0 bg-border transition-colors hover:bg-accent focus-visible:bg-accent", flat ? "h-px cursor-row-resize after:absolute after:inset-x-0 after:-inset-y-1" : "w-px cursor-col-resize after:absolute after:-inset-x-1 after:inset-y-0")} />
  );
}
export function Editor() {
  const project = useProject((s) => s.project);
  const seq = useProject((s) => s.seq);
  const { left, right, bottom, showLeft, showRight, showMixer, showCurves } = useUi((s) => s);
  if (!project) return null;
  return (
    <div className="flex h-full flex-col">
      <Toolbar />
      <div className="flex min-h-0 flex-1">
        {showLeft && <><div className="shrink-0" style={{ width: left }}><Browser /></div><Splitter of="left" label="Width of the library" sign={1} /></>}
        <Preview />
        {showRight && <><Splitter of="right" label="Width of the inspector" sign={-1} /><div className="shrink-0" style={{ width: right }}><Inspector /></div></>}
      </div>
      <Splitter of="bottom" label="Height of the timeline" sign={-1} />
      <div className="flex min-h-0 shrink-0" style={{ height: bottom }}>
        <div className="flex min-w-0 flex-1 flex-col">
          <div className="min-h-0 flex-1"><Timeline /></div>
          {showCurves && <div className="h-1/2 min-h-32 shrink-0"><Curves /></div>}
        </div>
        {showMixer && <div className="max-w-[45%] shrink-0"><Mixer p={project} seq={seq} /></div>}
      </div>
    </div>
  );
}
