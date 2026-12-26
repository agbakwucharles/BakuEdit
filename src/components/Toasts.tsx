import { CircleAlert, CircleCheck, Info, TriangleAlert, X } from "lucide-react";
import { Button } from "@/components/ui";
import { useDrag } from "@/lib/drag";
import { cn } from "@/lib/utils";
import { dismiss, useToasts } from "@/stores/toasts";

const ICON = { info: <Info className="text-muted" />, ok: <CircleCheck className="text-ok" />, warn: <TriangleAlert className="text-warn" />, bad: <CircleAlert className="text-bad" /> };
export function Toasts() {
  const list = useToasts((s) => s.list);
  return (
    <div role="region" aria-label="Messages" className="pointer-events-none fixed right-3 bottom-3 z-70 flex w-88 flex-col gap-2">
      {list.map((t) => (
        <div key={t.id} role={t.tone === "bad" ? "alert" : "status"} data-toast={t.tone} className="pointer-events-auto flex items-start gap-2 rounded border bg-surface p-2.5 shadow-lg [&>svg]:mt-0.5 [&>svg]:size-4 [&>svg]:shrink-0">
          {ICON[t.tone]}
          <p className="selectable min-w-0 flex-1 break-words">{t.text}</p>
          {t.action && <Button size="sm" onClick={() => (t.action!.run(), dismiss(t.id))}>{t.action.label}</Button>}
          <Button variant="ghost" size="tiny" aria-label="Dismiss" onClick={() => dismiss(t.id)}><X /></Button>
        </div>
      ))}
    </div>
  );
}
/** What hangs on the pointer while something is dragged */
export function Ghost() {
  const { what, label, x, y, ok } = useDrag();
  return what && <div className={cn("pointer-events-none fixed top-0 left-0 z-80 max-w-56 truncate rounded border bg-surface px-2 py-1 shadow-lg", ok ? "border-accent" : "opacity-70")} style={{ transform: `translate(${x + 12}px, ${y + 10}px)` }}>{label}</div>;
}
