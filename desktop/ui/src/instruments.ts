// Folded-paper instruments: small flat-shaded shapes on a plain 2D canvas.
// Design source: the Vox2MIDI prototype.
import type { Instrument } from "./engine";

type Vec = number[];
type Mesh = { points: Vec[]; faces: number[][] };
type Part = Mesh & {
  at: Vec;
  color: "a" | "b";
  key?: number; // jumps with this note
  string?: boolean;
  horn?: boolean;
  puff?: number;
};
type Look = {
  id: Instrument;
  name: string;
  singing: Vec;
  quiet: Vec;
  line: string;
  /** Shadow, middle and light of the two papers. */
  a: Vec[];
  b: Vec[];
  size: number;
  turn: number;
  parts: Part[];
};

/** How the paper is held at this moment. */
export type Pose = {
  x: number;
  y: number;
  radius: number;
  stretchX: number;
  stretchY: number;
  roll: number;
  turn: number;
  tilt: number;
  loud: number;
  time: number;
  keys: number[];
};

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
export const mix = (a: Vec, b: Vec, t: number) => a.map((x, i) => x + (b[i] - x) * t);
export const css = (c: Vec) => `rgb(${c.map(Math.round).join()})`;

function box(w: number, h: number, d: number): Mesh {
  const points = [-1, 1].flatMap((x) =>
    [-1, 1].flatMap((y) => [-1, 1].map((z) => [(x * w * (y > 0 ? 0.86 : 1)) / 2, (y * h) / 2, (z * d * (y > 0 ? 0.86 : 1)) / 2])),
  );
  return { points, faces: [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]] };
}

/** A crumpled ball: a subdivided icosahedron, with every corner a little off. */
function ball(r: number, random: () => number): Mesh {
  const p = (1 + Math.sqrt(5)) / 2;
  const points = [
    [-1, p, 0], [1, p, 0], [-1, -p, 0], [1, -p, 0], [0, -1, p], [0, 1, p],
    [0, -1, -p], [0, 1, -p], [p, 0, -1], [p, 0, 1], [-p, 0, -1], [-p, 0, 1],
  ];
  const corners = [
    [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
    [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
  ];
  const middles = new Map<string, number>();
  const middle = (a: number, b: number) => {
    const id = `${Math.min(a, b)} ${Math.max(a, b)}`;
    if (!middles.has(id)) middles.set(id, points.push(mix(points[a], points[b], 0.5)) - 1);
    return middles.get(id)!;
  };
  const faces = corners.flatMap(([a, b, c]) => {
    const [x, y, z] = [middle(a, b), middle(b, c), middle(c, a)];
    return [[a, x, z], [b, y, x], [c, z, y], [x, y, z]];
  });
  const crumpled = points.map((q) => {
    const size = (r * (0.9 + random() * 0.18)) / Math.hypot(...q);
    return q.map((x) => x * size);
  });
  return { points: crumpled, faces };
}

/** A tube through rings of corners. */
function tube(rings: Vec[][]): Mesh {
  const n = rings[0].length;
  const faces = rings.slice(1).flatMap((_, i) =>
    rings[0].flatMap((_, j) => {
      const [a, b] = [i * n + j, i * n + ((j + 1) % n)];
      return [[a, b, b + n], [a, b + n, a + n]];
    }),
  );
  return { points: rings.flat(), faces };
}

const ring = (corners: number, twist: number, corner: (cos: number, sin: number) => Vec) =>
  Array.from({ length: corners }, (_, j) => {
    const angle = (j / corners) * Math.PI * 2 + twist;
    return corner(Math.cos(angle), Math.sin(angle));
  });

// The same crumples every time.
let seed = 7;
const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647;

const keys: Part[] = Array.from({ length: 7 }, (_, i) => ({
  ...box(0.27, 1.5 - (i % 2) * 0.25, 0.5), at: [(i - 3) * 0.29, 0, 0], color: i % 2 ? "a" : "b", key: i,
}));

const violinBody = [
  [-1.12, 0.12], [-1, 0.5], [-0.68, 0.68], [-0.36, 0.46], [-0.12, 0.4], [0.12, 0.54],
  [0.34, 0.5], [0.48, 0.14], [1.2, 0.1], [1.42, 0.17], [1.5, 0.05],
];
const violin: Part[] = [
  { ...tube(violinBody.map(([y, r], k) => ring(8, k * 0.14, (c, s) => [c * r, y, s * Math.min(0.27, r)]))), at: [0, 0, 0], color: "a" },
  ...[-0.09, -0.03, 0.03, 0.09].map((x): Part => ({ ...box(0.022, 2.1, 0.02), at: [x, 0.3, 0.31], color: "b", string: true })),
  { ...box(0.36, 0.09, 0.1), at: [0, -0.5, 0.28], color: "b" },
];

const hornBody = [[0.13, -1.2], [0.15, -0.8], [0.2, -0.3], [0.27, 0.1], [0.42, 0.45], [0.8, 0.78], [0.98, 0.86]];
const horn: Part[] = [
  { ...tube(hornBody.map(([r, z], k) => ring(9, k * 0.18, (c, s) => [c * r, s * r, z]))), at: [0, 0, 0], color: "a", horn: true },
  { ...ball(0.2, random), at: [0, 0, 0.35], color: "b" },
  { ...box(0.13, 0.42, 0.13), at: [0, 0.36, -0.35], color: "b", key: 0 },
  { ...box(0.13, 0.42, 0.13), at: [0, 0.3, -0.62], color: "b", key: 1 },
];

const cloud = [
  [-0.62, -0.12, 0, 0.55], [0.6, -0.18, 0.1, 0.52], [0, 0.22, -0.05, 0.68],
  [-0.15, -0.32, 0.42, 0.42], [0.95, -0.42, -0.1, 0.28], [-1.02, -0.4, 0.05, 0.27],
].map(([x, y, z, r], i): Part => ({ ...ball(r, random), at: [x, y, z], color: i === 3 ? "b" : "a", puff: 1 + i * 0.6 }));

const paper = (...shades: string[]) => shades.map(rgb);
const RED = paper("#a5341f", "#ec6b48", "#ffb596");
const YELLOW = paper("#c0780f", "#ffc42e", "#fff2ae");

export const LOOKS: Look[] = [
  { id: "keys", name: "Keys", singing: [246, 201, 69], quiet: [248, 232, 180], line: "#b8281a", a: RED, b: paper("#d3b391", "#fff0da", "#ffffff"), size: 0.95, turn: -0.42, parts: keys },
  { id: "strings", name: "Strings", singing: [245, 143, 124], quiet: [250, 216, 206], line: "#6a1b4d", a: paper("#4a1240", "#8f3177", "#dd86c5"), b: paper("#b9741a", "#ffc94d", "#fff0b0"), size: 0.92, turn: -0.42, parts: violin },
  { id: "lead", name: "Lead", singing: [103, 191, 230], quiet: [203, 231, 243], line: "#a81f1a", a: YELLOW, b: RED, size: 0.92, turn: -1.05, parts: horn },
  { id: "pad", name: "Pad", singing: [126, 203, 156], quiet: [212, 236, 220], line: "#8a2b12", a: paper("#6a6db6", "#b8b5ee", "#f6f2ff"), b: YELLOW, size: 0.82, turn: -0.42, parts: cloud },
];

export function drawInstrument(g: CanvasRenderingContext2D, look: Look, pose: Pose) {
  const { loud, time } = pose;
  const [cr, sr, ct, st, cl, sl] = [pose.roll, pose.turn, pose.tilt].flatMap((a) => [Math.cos(a), Math.sin(a)]);
  const faces: { corners: Vec[]; depth: number; light: number; shades: Vec[] }[] = [];
  for (const part of look.parts) {
    const puff = part.puff ? 1 + loud * (0.12 + 0.28 * Math.sin(time * 3 + part.puff * 2)) : 1;
    const jump = part.key === undefined ? 0 : pose.keys[part.key] * 0.42;
    const swing = part.string ? Math.sin(time * 46 + part.at[0] * 9) * 0.05 * loud : 0;
    const placed = part.points.map((p) => {
      const wide = part.horn && p[2] > 0.4 ? 1 + loud * 0.38 : 1;
      const x = (p[0] * puff + part.at[0] + swing * (1 - Math.abs(p[1]))) * wide;
      const y = (p[1] * puff + part.at[1] + jump) * wide;
      const z = p[2] * puff + part.at[2];
      const depth = z * ct - x * st;
      const px = (x * ct + z * st) * pose.stretchX;
      const py = (y * cl - depth * sl) * pose.stretchY;
      return [px * cr - py * sr, px * sr + py * cr, y * sl + depth * cl];
    });
    for (const face of part.faces) {
      const corners = face.map((i) => placed[i]);
      const [u, w] = [1, 2].map((i) => corners[i].map((x, axis) => x - corners[0][axis]));
      const normal = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
      const facing = Math.sign(normal[2] || 1) / (Math.hypot(...normal) || 1);
      faces.push({
        corners,
        depth: corners.reduce((sum, c) => sum + c[2], 0) / corners.length,
        light: (normal[0] * -0.45 + normal[1] * 0.72 + normal[2] * 0.53) * facing,
        shades: look[part.color],
      });
    }
  }
  faces.sort((a, b) => a.depth - b.depth);
  g.lineJoin = "round";
  g.lineWidth = 0.8;
  for (const { corners, light, shades } of faces) {
    const t = Math.max(0, Math.min(1, (light + 0.35) / 1.3)) * 2;
    g.fillStyle = g.strokeStyle = css(t < 1 ? mix(shades[0], shades[1], t) : mix(shades[1], shades[2], t - 1));
    g.beginPath();
    for (const [x, y, z] of corners) {
      const near = (pose.radius * 4.6) / (4.6 - z);
      g.lineTo(pose.x + x * near, pose.y - y * near);
    }
    g.closePath();
    g.fill();
    g.stroke();
  }
}
