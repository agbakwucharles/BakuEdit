import { Plus, Search, Star } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ContextMenu, Input, type MenuItem } from "@/components/ui";
import { type Dragged, startDrag } from "@/lib/drag";
import { cn } from "@/lib/utils";
import { report } from "@/stores/toasts";
import { toggleFavorite, useUi } from "@/stores/ui";

export function SearchBox({ value, onChange, label, children }: { value: string; onChange: (v: string) => void; label: string; children?: ReactNode }) {
  return (
    <div className="flex shrink-0 items-center gap-1 border-b p-2">
      <div className="relative min-w-0 flex-1">
        <Search className="pointer-events-none absolute top-1.75 left-2 size-3.5 text-faint" aria-hidden />
        <Input type="search" aria-label={label} placeholder={label} value={value} onChange={(e) => onChange(e.target.value)} className="pl-7" />
      </div>
      {children}
    </div>
  );
}
export function Chips<T extends string>({ items, value, onChange, label }: { items: readonly { id: T; name: string }[]; value: T; onChange: (v: T) => void; label: string }) {
  return (
    <div role="radiogroup" aria-label={label} className="flex shrink-0 flex-wrap gap-1 border-b p-2">
      {items.map((i) => (
        <button key={i.id} type="button" role="radio" aria-checked={value === i.id} onClick={() => onChange(i.id)} className={cn("h-5.5 rounded-full border px-2 text-xs", value === i.id ? "border-transparent bg-accent-solid text-white" : "border-border text-muted hover:text-foreground")}>
          {i.name}
        </button>
      ))}
    </div>
  );
}
export function Heart({ kind, id, name, className }: { kind: string; id: string; name: string; className?: string }) {
  const on = useUi((s) => s.favorites.has(`${kind}:${id}`));
  return (
    <button type="button" aria-pressed={on} aria-label={on ? `Remove ${name} from the favorites` : `Add ${name} to the favorites`} onClick={(e) => (e.stopPropagation(), toggleFavorite(kind, id).catch(report))} onPointerDown={(e) => e.stopPropagation()} className={cn("flex size-5 items-center justify-center rounded [&_svg]:size-3.5", on ? "text-warn" : "text-faint hover:text-foreground", className)}>
      <Star fill={on ? "currentColor" : "none"} />
    </button>
  );
}
/** One thing in a grid. Double click, Enter or the button use it, and dragging places it. */
export function Tile({ what, name, picture, note, add, addLabel, favorite, menu, selected, onSelect, wide }: { what: Dragged; name: string; picture: ReactNode; note?: ReactNode; add: () => void; addLabel: string; favorite?: string; menu?: () => MenuItem[]; selected?: boolean; onSelect?: (e: React.MouseEvent) => void; wide?: boolean }) {
  const body = (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      aria-label={name}
      data-tile={name}
      onPointerDown={(e) => startDrag(e, what, name)}
      onClick={onSelect}
      onDoubleClick={add}
      onKeyDown={(e) => e.key === "Enter" && e.target === e.currentTarget && add()}
      className={cn("tile group relative flex min-w-0 flex-col overflow-hidden rounded border bg-surface hover:border-strong", selected && "border-accent ring-1 ring-accent")}
    >
      <div className={cn("relative w-full overflow-hidden bg-[#17171a]", wide ? "aspect-video" : "aspect-square")}>{picture}</div>
      <div className="flex h-6 items-center gap-1 px-1.5 text-xs">
        <span className="min-w-0 flex-1 truncate" title={name}>{name}</span>
        {note}
      </div>
      <div className="absolute top-1 right-1 flex gap-0.5 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100">
        {favorite && <Heart kind={favorite} id={"id" in what ? what.id : ""} name={name} className="bg-black/70 text-white" />}
        <button type="button" aria-label={`${addLabel}: ${name}`} title={addLabel} onPointerDown={(e) => e.stopPropagation()} onClick={(e) => (e.stopPropagation(), add())} onDoubleClick={(e) => e.stopPropagation()} className="flex size-5 items-center justify-center rounded bg-accent-solid text-white hover:brightness-110">
          <Plus className="size-3.5" />
        </button>
      </div>
    </div>
  );
  return menu ? <ContextMenu items={menu}>{body}</ContextMenu> : body;
}
export const Grid = ({ children, min = 104 }: { children: ReactNode; min?: number }) => (
  <div className="grid content-start gap-2 p-2" style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${min}px, 1fr))` }}>
    {children}
  </div>
);
export const Nothing = ({ children }: { children: ReactNode }) => <div className="flex flex-col items-center gap-3 px-6 py-10 text-center text-muted">{children}</div>;

/** Whether an element has been on the screen, so that pictures are only made for what someone looks at */
export function useSeen<T extends HTMLElement>(): [React.RefObject<T | null>, boolean] {
  const ref = useRef<T>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    if (seen || !ref.current) return;
    const o = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && setSeen(true), { rootMargin: "120px" });
    o.observe(ref.current);
    return () => o.disconnect();
  }, [seen]);
  return [ref, seen];
}
export const matches = (q: string, ...text: (string | undefined | null)[]) => {
  const all = text.join(" ").toLowerCase();
  return q.toLowerCase().split(/\s+/).every((w) => all.includes(w));
};
