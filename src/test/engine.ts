/** A stand-in for the engine that remembers what was asked */
import { SECOND } from "@/lib/time";
import { newProject } from "@/timeline/ops";
import type { Media, Project } from "@/types/project";

type Args = Record<string, unknown>;
export const asked: { cmd: string; args: Args }[] = [];
const EMPTY = new Set(["jobs", "exports", "projectRecent", "projectRecoverable", "projectBackups", "presets", "templates", "favorites", "models"]);
let answers: Record<string, (a: Args) => unknown> = {};
/** Sets the answer for a request. */
export const answer = (cmd: string, f: (a: Args) => unknown) => void (answers[cmd] = f);
const call = async (cmd: string, args: Args = {}): Promise<unknown> => {
  asked.push({ cmd, args });
  if (answers[cmd]) return answers[cmd](args);
  // The engine answers when there is a new picture, and here there is none.
  if (cmd === "picture") return new Promise(() => undefined);
  return EMPTY.has(cmd) ? [] : null;
};
export const engine = { desktop: false, call, bytes: async (cmd: string, args: Args = {}) => (await call(cmd, args), new ArrayBuffer(0)) };

export function reset(): void {
  asked.length = 0;
  answers = {};
}

export function video(id: string, seconds: number, more: Partial<Media> = {}): Media {
  return { id, name: `${id}.mp4`, kind: "video", path: `/media/${id}.mp4`, size: 1000, fingerprint: id, duration: seconds * SECOND, width: 1920, height: 1080, fps: { num: 30, den: 1 }, hasVideo: true, hasAudio: true, hasAlpha: false, channels: 2, sampleRate: 48000, videoCodec: "h264", audioCodec: "aac", color: "bt709", ...more };
}
export const sound = (id: string, seconds: number): Media => video(id, seconds, { kind: "audio", name: `${id}.wav`, hasVideo: false, width: 0, height: 0 });
export const start = (...media: Media[]): Project => ({ ...newProject("Test"), media });
