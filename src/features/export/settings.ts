/** What an export can be, and how large it becomes */
import { SECOND } from "@/lib/time";
import type { Rate, Ticks } from "@/types/project";

export interface ExportSettings {
  path: string; format: string; video: string; audio: string; width: number; height: number; fps: Rate; quality: number; bitrate: number; audioBitrate: number; hardware: boolean; transparent: boolean;
  start: Ticks | null; end: Ticks | null; captions: "burn" | "embed" | "sidecar" | "none"; loudness: number | null; attribution: boolean;
}
export interface Capabilities { encoders: string[]; decoders: string[]; filters: string[]; hwaccels: string[]; hardware: string[] }
export const FORMATS: { id: string; name: string; video: string[]; audio: string[]; kind: "video" | "picture" | "audio"; hint: string }[] = [
  { id: "mp4", name: "MP4", video: ["h264", "hevc", "av1"], audio: ["aac", "opus", "mp3", "none"], kind: "video", hint: "Plays nearly everywhere" },
  { id: "mov", name: "MOV", video: ["h264", "hevc", "prores"], audio: ["aac", "pcm", "none"], kind: "video", hint: "For Apple devices and further editing" },
  { id: "webm", name: "WebM", video: ["vp9", "av1"], audio: ["opus", "none"], kind: "video", hint: "For web pages, with transparency" },
  { id: "mkv", name: "MKV", video: ["h264", "hevc", "av1", "vp9", "prores"], audio: ["aac", "opus", "flac", "pcm", "mp3", "none"], kind: "video", hint: "For archives, takes every codec" },
  { id: "gif", name: "GIF", video: [], audio: [], kind: "picture", hint: "Short loops without sound" },
  { id: "png", name: "PNG pictures", video: [], audio: [], kind: "picture", hint: "One file per picture in a folder" },
  { id: "wav", name: "WAV", video: [], audio: [], kind: "audio", hint: "Sound without loss" },
  { id: "flac", name: "FLAC", video: [], audio: [], kind: "audio", hint: "Sound without loss, smaller" },
  { id: "mp3", name: "MP3", video: [], audio: [], kind: "audio", hint: "Sound for everything" },
  { id: "m4a", name: "M4A", video: [], audio: [], kind: "audio", hint: "Sound for Apple devices" },
  { id: "ogg", name: "OGG", video: [], audio: [], kind: "audio", hint: "Sound in Opus" },
];
export const CODECS: Record<string, { name: string; needs: string[] }> = {
  h264: { name: "H.264", needs: ["libx264", "libopenh264", "h264_videotoolbox", "h264_mf"] }, hevc: { name: "H.265 (HEVC)", needs: ["libx265", "hevc_videotoolbox", "hevc_mf"] }, av1: { name: "AV1", needs: ["libsvtav1", "libaom-av1", "librav1e"] }, vp9: { name: "VP9", needs: ["libvpx-vp9"] }, prores: { name: "ProRes", needs: ["prores_ks"] },
  aac: { name: "AAC", needs: ["aac"] }, opus: { name: "Opus", needs: ["libopus"] }, mp3: { name: "MP3", needs: ["libmp3lame", "libshine"] }, flac: { name: "FLAC", needs: ["flac"] }, pcm: { name: "PCM, without loss", needs: ["pcm_s24le"] }, none: { name: "No sound", needs: [] },
};
export const formatOf = (id: string) => FORMATS.find((f) => f.id === id) ?? FORMATS[0]!;
/** Whether the FFmpeg of this computer can write a codec */
export const can = (caps: Capabilities | null, codec: string) => !caps || !CODECS[codec]?.needs.length || CODECS[codec].needs.some((n) => caps.encoders.includes(n));
export const canClear = (s: Pick<ExportSettings, "format" | "video">) => s.format === "png" || s.video === "prores" || (s.video === "vp9" && s.format === "webm");
export const canEmbed = (s: Pick<ExportSettings, "format">) => ["mp4", "mov", "mkv", "webm"].includes(s.format);

export type Look = Partial<Omit<ExportSettings, "path" | "start" | "end">> & { /** Long side of the picture */ side?: number; aspect?: [number, number] };
/** For places where videos are published. Sizes and rates follow what these services recommend publicly. */
export const SOCIAL: { id: string; name: string; note: string; look: Look }[] = [
  { id: "youtube", name: "YouTube, 1080p", note: "16:9, −14 LUFS", look: { format: "mp4", video: "h264", audio: "aac", audioBitrate: 384, quality: 78, side: 1920, aspect: [16, 9], loudness: -14 } },
  { id: "youtube4k", name: "YouTube, 4K", note: "16:9, −14 LUFS", look: { format: "mp4", video: "h264", audio: "aac", audioBitrate: 384, quality: 78, side: 3840, aspect: [16, 9], loudness: -14 } },
  { id: "vertical", name: "Shorts, Reels and TikTok", note: "9:16, 1080 × 1920", look: { format: "mp4", video: "h264", audio: "aac", audioBitrate: 256, quality: 74, side: 1920, aspect: [9, 16], loudness: -14 } },
  { id: "feed", name: "Instagram feed", note: "4:5, 1080 × 1350", look: { format: "mp4", video: "h264", audio: "aac", audioBitrate: 256, quality: 72, side: 1350, aspect: [4, 5], loudness: -14 } },
  { id: "square", name: "Square post", note: "1:1, 1080 × 1080", look: { format: "mp4", video: "h264", audio: "aac", audioBitrate: 256, quality: 72, side: 1080, aspect: [1, 1], loudness: -14 } },
  { id: "linkedin", name: "LinkedIn and X", note: "16:9, 1080p", look: { format: "mp4", video: "h264", audio: "aac", audioBitrate: 192, quality: 70, side: 1920, aspect: [16, 9], loudness: -14 } },
  { id: "podcast", name: "Podcast", note: "MP3, −16 LUFS", look: { format: "mp3", audioBitrate: 160, loudness: -16 } },
  { id: "small", name: "Small file for messages", note: "720p", look: { format: "mp4", video: "h264", audio: "aac", audioBitrate: 128, quality: 48, side: 1280 } },
  { id: "master", name: "Master for archives", note: "ProRes and PCM", look: { format: "mov", video: "prores", audio: "pcm", quality: 90 } },
];
/** Bits per pixel that the encoders need about at quality 70, for ordinary footage */
const COST: Record<string, number> = { h264: 0.085, hevc: 0.055, av1: 0.045, vp9: 0.055 };
/** Bytes, or undefined where nobody can tell. This is a guess: noise and motion decide. */
export function estimate(s: ExportSettings, length: Ticks): number | undefined {
  const sec = length / SECOND;
  const f = formatOf(s.format);
  const sound = f.kind === "audio" ? (s.format === "wav" ? 2304 : s.format === "flac" ? 1300 : s.audioBitrate) : s.audio === "none" || f.kind === "picture" ? 0 : s.audio === "pcm" ? 2304 : s.audio === "flac" ? 1300 : s.audioBitrate;
  if (f.kind === "audio") return (sound * 1000 * sec) / 8;
  if (f.kind === "picture") return undefined;
  const px = s.width * s.height * (s.fps.num / s.fps.den);
  const video = s.bitrate && s.video !== "prores" ? s.bitrate * 1000 : s.video === "prores" ? px * (s.transparent ? 5.3 : s.quality > 75 ? 3.5 : 2.4) : px * COST[s.video]! * 2 ** ((s.quality - 70) / 12);
  return ((video + sound * 1000) * sec) / 8;
}
