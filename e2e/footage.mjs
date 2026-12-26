/**
 * Original footage for the test and for the pictures in the README: small landscapes, drawn and encoded by BakuEdit
 * itself. So the repository needs no videos, and nothing here belongs to anyone else.
 */
import { Board, SEC } from "../scripts/board.mjs";

const SIZE = [1280, 720];
const wave = (d, a, b, n = 2) => Array.from({ length: n * 2 + 1 }, (_, i) => [(d * i) / (n * 2), i % 2 ? b : a]);
const scenes = {
  Dawn: (b, d) => {
    b.shape("sky", "rectangle", 0, d, [1.02, 1.02], "#26406b", { fill2: "#ffb27a", angle: 90 });
    b.shape("sun", "ellipse", 0, d, [0, 0.2], "#fff0c2", { square: true, keys: { y: [[0, 0.2, "linear"], [d, -0.06]], x: [[0, 0.1, "linear"], [d, 0.14]] }, fx: { glow: { amount: 1, radius: 60 } } });
    for (const [i, [x, y, w, h, c]] of [[-0.3, 0.32, 0.9, 0.62, "#5b5a83"], [0.32, 0.36, 1, 0.66, "#47466f"], [0, 0.46, 1.2, 0.5, "#2d2f52"], [-0.4, 0.52, 1, 0.4, "#1c1f3b"]].entries()) b.shape(`hill${i}`, "triangle", 0, d, [w, h], c, { pos: [x, y], keys: { x: [[0, x - 0.01 * (i + 1), "linear"], [d, x + 0.012 * (i + 1)]] } });
    b.shape("ground", "rectangle", 0, d, [1.1, 0.14], "#11132a", { pos: [0, 0.45] });
  },
  City: (b, d) => {
    b.shape("sky", "rectangle", 0, d, [1.02, 1.02], "#0c0f2b", { fill2: "#5a2a6b", angle: 90 });
    b.shape("moon", "ellipse", 0, d, [0, 0.13], "#f3f0ff", { square: true, pos: [0.3, -0.28], fx: { glow: { amount: 0.7, radius: 45 } } });
    let k = 7;
    const rnd = () => (k = (k * 16807) % 2147483647) / 2147483647;
    for (let i = 0; i < 11; i++) {
      const [x, h, w] = [-0.5 + i * 0.1, 0.3 + rnd() * 0.42, 0.075 + rnd() * 0.02];
      b.shape(`house${i % 2}`, "rectangle", i % 2 ? 0 : 0, d, [w, h], ["#191c3d", "#22264d", "#141733"][i % 3], { pos: [x, 0.5 - h / 2] });
      b.tracks.at(-1).name = `house-${i}`;
      for (let j = 0; j < 4; j++) b.shape(`light${i}-${j}`, "rectangle", 0, d, [0.012, 0.03], rnd() > 0.4 ? "#ffd27a" : "#7ab8ff", { pos: [x - 0.018 + (j % 2) * 0.036, 0.5 - h + 0.06 + Math.floor(j / 2) * 0.09], keys: { opacity: wave(d, 0.95, 0.35 + rnd() * 0.6, 1 + Math.floor(rnd() * 3)) } });
    }
    b.shape("street", "rectangle", 0, d, [1.1, 0.06], "#080a1a", { pos: [0, 0.48] });
  },
  Sea: (b, d) => {
    b.shape("sky", "rectangle", 0, d, [1.02, 1.02], "#7fd1e8", { fill2: "#fdf0d0", angle: 90 });
    b.shape("sun", "ellipse", 0, d, [0, 0.16], "#fff7d6", { square: true, pos: [-0.26, -0.2] });
    b.shape("sea", "rectangle", 0, d, [1.1, 0.5], "#1f8fa8", { fill2: "#0b4a63", angle: 90, pos: [0, 0.28] });
    b.shape("sail", "triangle", 0, d, [0.09, 0.24], "#fbfbf8", { keys: { x: [[0, -0.16, "linear"], [d, 0.16]], y: wave(d, -0.07, -0.05), rotation: wave(d, -4, 4) } });
    b.shape("hull", "rectangle", 0, d, [0.12, 0.035], "#b0392b", { radius: 0.015, keys: { x: [[0, -0.16, "linear"], [d, 0.16]], y: wave(d, 0.07, 0.09), rotation: wave(d, -4, 4) } });
    for (let i = 0; i < 6; i++) b.shape(`wave${i}`, "ellipse", 0, d, [0.5, 0.035], "#d6f3f7", { opacity: 0.16 + i * 0.03, pos: [0, 0], keys: { x: wave(d, -0.35 + i * 0.13, -0.27 + i * 0.13), y: wave(d, 0.14 + i * 0.06, 0.155 + i * 0.06, 3) } });
  },
  Desert: (b, d) => {
    b.shape("sky", "rectangle", 0, d, [1.02, 1.02], "#f7b267", { fill2: "#f4845f", angle: 90 });
    b.shape("sun", "ellipse", 0, d, [0, 0.26], "#fff1cf", { square: true, keys: { y: [[0, -0.12, "linear"], [d, 0.02]] } });
    for (const [i, [x, y, w, h, c]] of [[-0.35, 0.36, 1.1, 0.5, "#d9623d"], [0.38, 0.42, 1.2, 0.5, "#b8472f"], [-0.1, 0.56, 1.5, 0.52, "#8a2f26"]].entries()) b.shape(`dune${i}`, "ellipse", 0, d, [w, h], c, { keys: { x: [[0, x + 0.02 * (i + 1), "linear"], [d, x - 0.02 * (i + 1)]], y: [[0, y], [d, y]] } });
  },
};
export const NAMES = Object.keys(scenes);

export async function footage(call, folder, seconds = 6) {
  const out = {};
  for (const [name, draw] of Object.entries(scenes)) {
    const b = new Board(name, SIZE, 30, "#000000");
    draw(b, seconds);
    b.adjust(0, seconds, { fx: { grain: { amount: 0.12, size: 1.6 }, vignette: { amount: 0.35, radius: 0.6, softness: 0.6 } } });
    const now = new Date().toISOString();
    const project = { format: "bakuedit", version: 1, id: name, name, createdAt: now, modifiedAt: now, settings: b.settings, media: [], sequences: [{ id: "root", name, tracks: b.tracks }], root: "root" };
    out[name] = `${folder}/${name}.mp4`;
    await call.job("export", { project, sequence: "root", settings: { path: out[name], format: "mp4", video: "h264", audio: "none", width: SIZE[0], height: SIZE[1], fps: { num: 30, den: 1 }, quality: 80, bitrate: 0, audioBitrate: 192, hardware: false, transparent: false, start: null, end: null, captions: "none", loudness: null, attribution: false } });
  }
  return out;
}
export { SEC };
