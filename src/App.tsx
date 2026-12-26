import { useEffect, useState } from "react";
import { Ghost, Toasts } from "@/components/Toasts";
import { TipProvider } from "@/components/ui";
import { Dialogs } from "@/features/editor/Dialogs";
import { Editor } from "@/features/editor/Editor";
import { Home } from "@/features/home/Home";
import { listen } from "@/lib/commands";
import { guard, receive, startAutosave, startTitle } from "@/lib/document";
import { closeWindow, onClose, onFiles, onOpened } from "@/lib/platform";
import { insert } from "@/lib/insert";
import { message } from "@/lib/utils";
import { Ask } from "@/stores/ask";
import { poll } from "@/stores/jobs";
import { loadLibrary } from "@/stores/library";
import { loadPresets } from "@/stores/presets";
import { isDirty, startSync, useProject } from "@/stores/project";
import { loadSettings, useSettings } from "@/stores/settings";
import { attempt, report } from "@/stores/toasts";
import { loadUi } from "@/stores/ui";

function useAppearance() {
  const { theme, textScale, contrast, calm } = useSettings();
  useEffect(() => {
    const el = document.documentElement;
    const q = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => el.classList.toggle("dark", theme === "dark" || (theme === "system" && q.matches));
    apply();
    el.classList.toggle("contrast-more", contrast);
    el.classList.toggle("calm", calm);
    el.style.setProperty("--text-scale", String(textScale));
    q.addEventListener("change", apply);
    return () => q.removeEventListener("change", apply);
  }, [theme, textScale, contrast, calm]);
}
export function App() {
  const [state, setState] = useState<"loading" | "ready" | string>("loading");
  const [over, setOver] = useState(false);
  const open = useProject((s) => !!s.project);
  useAppearance();
  useEffect(() => {
    Promise.all([loadSettings(), loadUi(), loadPresets()]).then(() => setState("ready"), (e: unknown) => setState(message(e)));
    loadLibrary().catch(report);
    // Packs that come with the app are set up at the first start. The library shows them when they are done.
    void poll().then(() => attempt(loadLibrary));
  }, []);
  useEffect(() => {
    if (state !== "ready") return;
    const offs = [
      listen(), startAutosave(), startTitle(), startSync(report),
      onClose(() => {
        if (!isDirty(useProject.getState())) return true;
        guard(() => attempt(closeWindow));
        return false;
      }),
      onFiles(() => setOver(true), (paths, x, y) => {
        setOver(false);
        const lanes = document.elementFromPoint(x, y)?.closest("[data-lanes]");
        attempt(async () => {
          const media = await receive(paths);
          // Files that land on the timeline are placed there as well.
          if (lanes && media.length) await insert({ kind: "media", ids: media.map((m) => m.id) });
        });
      }, () => setOver(false)),
      onOpened((paths) => attempt(async () => void (await receive(paths)))),
    ];
    return () => offs.forEach((f) => f());
  }, [state]);
  if (state === "loading") return null;
  if (state !== "ready") return <main role="alert" className="flex h-full flex-col items-center justify-center gap-2 p-10 text-center"><h1 className="text-lg font-semibold">BakuEdit could not start</h1><p className="selectable max-w-lg text-muted">{state}</p></main>;
  return (
    <TipProvider>
      {open ? <Editor /> : <Home />}
      <Dialogs />
      <Ask />
      <Toasts />
      <Ghost />
      {over && <div className="pointer-events-none fixed inset-0 z-90 flex items-center justify-center border-4 border-accent bg-black/40 text-lg font-medium text-white">Drop to import</div>}
    </TipProvider>
  );
}
