/** The project document. It mirrors `crates/engine/src/model.rs`, and `docs/PROJECT_FORMAT.md` describes it. */

/** Whole ticks: 705,600,000 per second */
export type Ticks = number;
export interface Rate { num: number; den: number }

export interface Project {
  format: "bakuedit";
  version: number;
  id: string;
  name: string;
  createdAt: string;
  modifiedAt: string;
  settings: ProjectSettings;
  media: Media[];
  sequences: Sequence[];
  root: string;
  origin?: { template: string; name: string; author: string; license: string };
}
export interface ProjectSettings { width: number; height: number; fps: Rate; background: string; masterVolume: number; limiter: boolean }

export type MediaKind = "video" | "audio" | "image" | "svg";
export interface AssetRef { id: string; pack: string; sha256: string; license: string; author: string; attribution: string; redistribution: boolean }
export interface Media {
  id: string;
  name: string;
  kind: MediaKind;
  path: string;
  relPath?: string;
  size: number;
  fingerprint: string;
  duration: Ticks;
  width: number;
  height: number;
  fps: Rate;
  hasVideo: boolean;
  hasAudio: boolean;
  hasAlpha: boolean;
  channels: number;
  sampleRate: number;
  videoCodec: string;
  audioCodec: string;
  color: string;
  proxy?: string;
  asset?: AssetRef;
  beats?: Ticks[];
  placeholder?: string;
}

export interface Sequence { id: string; name: string; tracks: Track[]; markers?: Marker[]; inPoint?: Ticks; outPoint?: Ticks }
export interface Marker { id: string; time: Ticks; label: string; color: string }
export type TrackKind = "video" | "audio" | "text" | "caption" | "overlay" | "adjustment";
export interface Track {
  id: string;
  kind: TrackKind;
  name: string;
  locked: boolean;
  muted: boolean;
  solo: boolean;
  hidden: boolean;
  height: number;
  volume: number;
  pan: number;
  duck?: Duck;
  clips: Clip[];
}
/** `attack` and `release` are seconds, `amountDb` is how much quieter the track becomes. */
export interface Duck { source: string; thresholdDb: number; amountDb: number; attack: number; release: number }

export type ClipKind = "media" | "text" | "caption" | "shape" | "solid" | "adjustment" | "sequence";
export const BLENDS = ["normal", "multiply", "screen", "overlay", "darken", "lighten", "colorDodge", "colorBurn", "hardLight", "softLight", "difference", "exclusion", "add", "subtract"] as const;
export type Blend = (typeof BLENDS)[number];

export interface Clip {
  id: string;
  name: string;
  kind: ClipKind;
  start: Ticks;
  duration: Ticks;
  disabled: boolean;
  group?: string;
  link?: string;
  media?: string;
  sequence?: string;
  sourceIn: Ticks;
  speed: number;
  reversed: boolean;
  freeze: boolean;
  preservePitch: boolean;
  ramp?: RampPoint[];
  transform: Transform;
  blend: Blend;
  backdrop?: Backdrop;
  keyframes?: Record<string, Keyframe[]>;
  animations: Animations;
  effects?: Effect[];
  grade?: Grade;
  masks?: Mask[];
  chroma?: Chroma;
  cutout?: Cutout;
  text?: TextStyle;
  shape?: Shape;
  color?: string;
  transitionIn?: Transition;
  transitionOut?: Transition;
  audio: AudioProps;
  field?: string;
}
export interface RampPoint { at: number; speed: number }
export type Fit = "contain" | "cover" | "stretch" | "none";
export interface Transform {
  x: number;
  y: number;
  scale: number;
  scaleX: number;
  scaleY: number;
  rotation: number;
  anchorX: number;
  anchorY: number;
  opacity: number;
  flipH: boolean;
  flipV: boolean;
  cropL: number;
  cropT: number;
  cropR: number;
  cropB: number;
  corners?: number[];
  fit: Fit;
}
export interface Backdrop { kind: "blur" | "color"; amount: number; color: string }
export type Ease = string | [number, number, number, number];
export interface Keyframe { t: Ticks; v: number; e: Ease }
export type Props = Record<string, unknown>;
export interface Animations { in?: Animation; out?: Animation; loop?: Animation }
export interface Animation { preset: string; duration: Ticks; intensity: number; direction: number; ease?: Ease; repeat: number; props?: Props }
export interface Effect { id: string; kind: string; enabled: boolean; params: Record<string, number> }
export interface Grade { values: Record<string, number>; curves?: Record<string, [number, number][]>; lut?: string; lutAmount: number; filter?: string; filterAmount: number }
export interface Mask { id: string; kind: "rectangle" | "ellipse" | "polygon"; invert: boolean; feather: number; x: number; y: number; w: number; h: number; rotation: number; points: [number, number][] }
export interface Chroma { color: string; similarity: number; smoothness: number; spill: number }
export interface Cutout { cache: string; grow: number; feather: number }
export interface Transition { kind: string; duration: Ticks; ease: Ease; params: Record<string, number> }

export interface TextStyle {
  content: string;
  font: string;
  weight: number;
  italic: boolean;
  size: number;
  color: string;
  gradient?: string;
  gradientAngle: number;
  outlineColor: string;
  outline: number;
  shadowColor: string;
  shadow: number;
  shadowX: number;
  shadowY: number;
  background?: string;
  padding: number;
  radius: number;
  accent?: string;
  accentSide: "left" | "right" | "top" | "bottom";
  letterSpacing: number;
  lineHeight: number;
  align: "center" | "left" | "right";
  valign: "middle" | "top" | "bottom";
  width: number;
  uppercase: boolean;
  reveal?: Reveal;
  highlight?: string;
  highlightBackground?: string;
  words?: Ticks[];
}
export const REVEALS = ["type", "fade", "rise", "pop", "slide", "blur", "wave"] as const;
export interface Reveal { unit: "char" | "word" | "line"; style: string; duration: Ticks; stagger: Ticks; exit: boolean }
export const SHAPES = ["rectangle", "ellipse", "triangle", "star", "polygon", "line", "arrow", "heart", "ring", "bubble"] as const;
export interface Shape {
  kind: (typeof SHAPES)[number];
  w: number;
  h: number;
  fill?: string | null;
  fill2?: string | null;
  angle: number;
  stroke?: string | null;
  strokeWidth: number;
  radius: number;
  sides: number;
}
export interface AudioProps {
  volume: number;
  gainDb: number;
  pan: number;
  muted: boolean;
  fadeIn: Ticks;
  fadeOut: Ticks;
  pitch: number;
  eq: [number, number, number, number];
  denoise: number;
  compress: number;
  limit: boolean;
  voice: boolean;
}

export const TRANSFORM: Transform = { x: 0, y: 0, scale: 1, scaleX: 1, scaleY: 1, rotation: 0, anchorX: 0.5, anchorY: 0.5, opacity: 1, flipH: false, flipV: false, cropL: 0, cropT: 0, cropR: 0, cropB: 0, fit: "contain" };
export const AUDIO: AudioProps = { volume: 1, gainDb: 0, pan: 0, muted: false, fadeIn: 0, fadeOut: 0, pitch: 0, eq: [0, 0, 0, 0], denoise: 0, compress: 0, limit: false, voice: false };
export const TEXT: TextStyle = {
  content: "Text", font: "Inter", weight: 700, italic: false, size: 0.08, color: "#ffffff", gradientAngle: 90, outlineColor: "#000000", outline: 0, shadowColor: "#000000b0", shadow: 0, shadowX: 0, shadowY: 0.05,
  padding: 0.35, radius: 0.15, accentSide: "left", letterSpacing: 0, lineHeight: 1.2, align: "center", valign: "middle", width: 0.8, uppercase: false,
};
export const SHAPE: Shape = { kind: "rectangle", w: 0.3, h: 0.3, fill: "#ef2f2f", angle: 90, strokeWidth: 0.01, radius: 0, sides: 5 };
