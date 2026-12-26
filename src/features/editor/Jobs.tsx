import { CircleAlert, CircleCheck, ListChecks, LoaderCircle, X } from "lucide-react";
import { useState } from "react";
import { Button, Dialog, IconButton } from "@/components/ui";
import { reveal } from "@/lib/platform";
import { clock } from "@/lib/time";
import { cn, fileName } from "@/lib/utils";
import { active, cancelJob, clearJobs, type Job, useJobs } from "@/stores/jobs";
import { attempt } from "@/stores/toasts";

/** Remaining seconds, once there is enough to go by */
export const remaining = (j: Job) => (j.state === "running" && j.progress && j.progress > 0.02 && j.elapsed > 2 ? (j.elapsed * (1 - j.progress)) / j.progress : undefined);
export function JobsButton() {
  const { list, open } = useJobs();
  const busy = list.filter(active);
  const all = busy.length ? busy.reduce((n, j) => n + (j.progress ?? 0), 0) / busy.length : 0;
  return (
    <div className="relative">
      <Button variant="ghost" size={busy.length ? "md" : "icon"} aria-label={busy.length ? `${busy.length} running tasks` : "Tasks"} title="Tasks" aria-expanded={open} onClick={() => useJobs.setState({ open: !open })}>
        {busy.length ? <><LoaderCircle className="animate-spin" /><span className="text-xs tabular-nums">{Math.round(all * 100)} %</span></> : <ListChecks />}
      </Button>
      {open && <Tray list={list} />}
    </div>
  );
}
function Tray({ list }: { list: Job[] }) {
  const done = list.some((j) => !active(j));
  return (
    <section aria-label="Tasks" className="absolute top-9 right-0 z-40 flex max-h-[70vh] w-96 flex-col rounded border bg-surface shadow-xl">
      <div className="flex h-8 shrink-0 items-center border-b pr-1 pl-3"><h2 className="flex-1 font-medium">Tasks</h2>{done && <Button variant="ghost" size="sm" onClick={() => attempt(() => clearJobs())}>Clear finished</Button>}<IconButton label="Close" size="tiny" onClick={() => useJobs.setState({ open: false })}><X /></IconButton></div>
      <ul className="overflow-y-auto">{[...list].reverse().map((j) => <Row key={j.id} j={j} />)}</ul>
      {!list.length && <p className="p-4 text-center text-muted">Exports, downloads and analyses appear here.</p>}
    </section>
  );
}
function Row({ j }: { j: Job }) {
  const [log, setLog] = useState(false);
  const left = remaining(j);
  const file = j.kind === "export" && j.state === "done" ? (j.result as { path?: string } | null)?.path : undefined;
  return (
    <li className="border-b px-3 py-2 last:border-0" data-job={j.state}>
      <div className="flex items-center gap-2">
        {j.state === "done" ? <CircleCheck className="size-4 shrink-0 text-ok" aria-label="Done" /> : j.state === "failed" ? <CircleAlert className="size-4 shrink-0 text-bad" aria-label="Failed" /> : j.state === "running" ? <LoaderCircle className="size-4 shrink-0 animate-spin text-muted" aria-label="Running" /> : <span className="size-4 shrink-0 rounded-full border" />}
        <span className="min-w-0 flex-1 truncate" title={j.title}>{j.title}</span>
        {active(j) ? <Button size="sm" onClick={() => attempt(() => cancelJob(j.id))}>Cancel</Button> : <IconButton label="Remove from the list" size="tiny" onClick={() => attempt(() => clearJobs(j.id))}><X /></IconButton>}
      </div>
      {active(j) && <div role="progressbar" aria-label={j.title} aria-valuenow={j.progress === null ? undefined : Math.round(j.progress * 100)} aria-valuemin={0} aria-valuemax={100} className="mt-1.5 h-1 overflow-hidden rounded bg-raised"><div className={cn("h-full bg-accent transition-[width]", j.progress === null && "w-1/3 animate-pulse")} style={j.progress === null ? undefined : { width: `${j.progress * 100}%` }} /></div>}
      <p className={cn("mt-1 text-xs text-muted", j.state === "failed" && "selectable text-bad")}>
        {j.state === "queued" ? "Waiting" : j.state === "cancelled" ? "Cancelled" : j.state === "failed" ? j.error : j.state === "done" ? `Took ${clock(j.elapsed)}` : [j.detail, j.progress !== null && `${Math.round(j.progress * 100)} %`, left !== undefined && `about ${clock(left)} left`].filter(Boolean).join(" · ")}
      </p>
      {(j.log.length > 0 || file) && (
        <div className="mt-1 flex gap-1.5">
          {file && <Button size="sm" onClick={() => attempt(() => reveal(file))} title={fileName(file)}>Show the file</Button>}
          {j.log.length > 0 && <Button size="sm" variant="ghost" onClick={() => setLog(true)}>Log</Button>}
        </div>
      )}
      <Dialog open={log} onClose={() => setLog(false)} size="lg" title={j.title} description="What happened, for finding the cause of a problem">
        <pre className="selectable font-mono text-xs whitespace-pre-wrap">{j.log.join("\n")}</pre>
      </Dialog>
    </li>
  );
}
