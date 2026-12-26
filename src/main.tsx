import { Component, type ReactNode, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "@/App";
import { Button } from "@/components/ui";
import { call } from "@/lib/engine";
import { message } from "@/lib/utils";
import { useProject } from "@/stores/project";
import "@/index.css";

/** Keeps the work when the interface fails. */
class Boundary extends Component<{ children: ReactNode }, { error: string | null }> {
  override state = { error: null };
  static getDerivedStateFromError = (e: unknown) => ({ error: message(e) });
  override componentDidCatch(): void {
    const { project, file } = useProject.getState();
    if (project) void call("projectAutosave", { project, path: file }).catch(() => undefined);
  }
  override render(): ReactNode {
    if (this.state.error === null) return this.props.children;
    return (
      <main role="alert" className="flex h-full flex-col items-center justify-center gap-3 p-10 text-center">
        <h1 className="text-lg font-semibold">Something went wrong</h1>
        <p className="selectable max-w-lg text-muted">{this.state.error}</p>
        <p className="max-w-lg text-muted">Your unsaved work was kept. After the restart you can recover it on the first screen.</p>
        <Button variant="primary" onClick={() => location.reload()}>Restart</Button>
      </main>
    );
  }
}
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Boundary>
      <App />
    </Boundary>
  </StrictMode>,
);
