/** The shapes of the canvas that the interface offers */
export const SHAPES: { name: string; ratio: [number, number] }[] = [
  { name: "16:9", ratio: [16, 9] },
  { name: "9:16", ratio: [9, 16] },
  { name: "1:1", ratio: [1, 1] },
  { name: "4:5", ratio: [4, 5] },
  { name: "3:2", ratio: [3, 2] },
  { name: "21:9", ratio: [21, 9] },
];
interface Size { width: number; height: number }
const even = (n: number) => Math.round(n / 2) * 2;
/** Keeps the short side, so that the sharpness stays about the same. Video needs even sizes. */
export function shaped(s: Size, [a, b]: [number, number]): Size {
  const short = Math.min(s.width, s.height);
  return a >= b ? { width: even((short * a) / b), height: even(short) } : { width: even(short), height: even((short * b) / a) };
}
export const shapeOf = (s: Size) => SHAPES.find((x) => Math.abs(s.width / s.height - x.ratio[0] / x.ratio[1]) < 0.01);
