import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import { useJobs } from "@/stores/jobs";
import { useProject } from "@/stores/project";
import { useSettings } from "@/stores/settings";
import { useToasts } from "@/stores/toasts";
import { useUi } from "@/stores/ui";
import { reset } from "@/test/engine";

// Every request of the interface goes to a small stand-in. The end-to-end test uses the real engine.
vi.mock("@/lib/engine", async (real) => ({ ...(await real<object>()), ...(await import("@/test/engine")).engine }));

const stores = [useProject, useUi, useSettings, useToasts, useJobs].map((s) => [s, s.getState()] as const);
afterEach(() => {
  cleanup();
  reset();
  for (const [s, v] of stores) (s as { setState: (v: unknown, all: true) => void }).setState(v, true);
});

// Browser features that jsdom lacks and Radix needs
Element.prototype.hasPointerCapture = () => false;
Element.prototype.setPointerCapture = () => undefined;
Element.prototype.releasePointerCapture = () => undefined;
Element.prototype.scrollIntoView = () => undefined;
HTMLCanvasElement.prototype.getContext = () => null;
vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
window.matchMedia ??= ((media: string) => ({ media, matches: false, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia;
