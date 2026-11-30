/**
 * FORMBOX: Kiste in beliebiger Form (Herz, Stern, Buchstabe, Ziffer, eigene Form …). Fenster: editor/shapeBoxGen.ts
 *
 * Herzstück ist eine Wand entlang einer beliebigen geschlossenen Mittellinie – in zwei Bauarten:
 *   flex      ein Streifen je Kontur, in den Biegungen mit Biegescharnier (nur Laser). Stoß mit Puzzle-Verschluss.
 *   segments  gerade Wandstücke, die innen an den Knicken aneinanderstoßen (Laser und Fräse, mit Dogbones).
 * Beide stecken mit Zapfen in Schlitzen von Boden und Ring. Löcher in der Form (A, O, 8 …) bekommen eine eigene innere Wand.
 *
 * Aufbau von außen nach innen: Plattenrand – Rand (rim) – Wand (t, Mittellinie in der Mitte) – Ring – Öffnung.
 * Alle Platten haben dasselbe Koordinatensystem; die Schlitze in Boden und Ring liegen deckungsgleich.
 *
 * Flex-Streifen: Die Seite, die auf dem Bett oben liegt, zeigt nach außen, die Oberkante bleibt oben.
 *
 * Nur Geometrie (Tests: tests/shapeBox.test.ts). Alles in mm, Y nach oben.
 */
import polygonClipping from "polygon-clipping";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import { simplifyPolygon } from "./polyOffset.ts";
import { type XY } from "./joints.ts";
import { flexCuts, type Panel } from "./box.ts";
import { ornamentBody, type OrnamentShape } from "./ornament.ts";
import { ellipse, poly, starPoints, stroke, smoothLoop } from "./seasonShapes.ts";
import { bounds, unionMany } from "./nameConnect.ts";

type P = { x: number; y: number };

export type WallKind = "flex" | "segments";
export const WALL_KINDS: WallKind[] = ["flex", "segments"];

export interface ShapeBoxOptions {
  area: MultiPolygon;  // Form (Maßstab mm), Außenkante der Platte ungefähr hier
  h: number;           // Gesamthöhe außen (Boden bis Oberkante Ring)
  t: number;           // Materialstärke
  kerf: number;        // Schnittspalt
  finger: number;      // gewünschte Zapfenlänge
  wall: WallKind;
  lid: boolean;        // Stülpdeckel aus zwei Platten
  rim: number;         // Plattenrand außerhalb der Wand
  bend: number;        // Flex: kleinster Biegeradius der Wand-Mittellinie
  tool: number;        // Wandstücke: Fräser Ø für Dogbones (0 = Laser)
}

/** Eine Wand (eine Kontur) – für Prüfungen und Anzeige */
export interface WallInfo { loop: P[]; length: number; tabs: number; tabLen: number[]; slotLen: number[] }

export interface ShapeBoxResult {
  panels: Panel[];
  walls: WallInfo[];
  error: string;       // Text-Schlüssel, leer = passt
  dropped: number;     // Teile der Form, die wegfallen (z. B. i-Punkt)
  W: number; D: number; H: number;
  longest: number;     // längstes Teil (Flex-Streifen können länger als das Bett werden)
}

// ---------- Formen ----------

export type ShapeKind = "circle" | "oval" | "triangle" | "square" | "pentagon" | "hexagon" | "octagon" | "heart" | "star" | "arch"
  | "tree" | "bell" | "ball" | "mitten" | "stocking" | "sweater" | "snowman" | "house"
  | "egg" | "bunny" | "pumpkin" | "ghost" | "flower" | "sun" | "shell" | "leaf" | "acorn" | "mushroom" | "letter" | "custom";
export const SHAPE_GROUPS: Record<string, ShapeKind[]> = {
  basic: ["circle", "oval", "triangle", "square", "pentagon", "hexagon", "octagon", "heart", "star", "arch"],
  christmas: ["tree", "bell", "ball", "mitten", "stocking", "sweater", "snowman", "house"],
  seasons: ["egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom"],
  own: ["letter", "custom"],
};
export const SHAPE_KINDS: ShapeKind[] = Object.values(SHAPE_GROUPS).flat();
/** Formen, deren Name schon beim Deko-Anhänger steht */
const ORNAMENT_NAMED: ShapeKind[] = ["heart", "star", "arch", "tree", "bell", "ball", "egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom"];
export const shapeLabelKey = (k: ShapeKind) => (ORNAMENT_NAMED.includes(k) ? "orn.shape." : "fbx.shape.") + k;

function regular(n: number): MultiPolygon {
  return poly(Array.from({ length: n }, (_, i) => { const a = Math.PI / 2 + ((2 * i + 1 + (n % 2 ? 1 : 0) * -1) * Math.PI) / n; return [Math.cos(a), Math.sin(a)] as XY; }));
}

/** Eigene, einfache Umrisse (für CNC Craft gezeichnet) */
function ownShape(k: ShapeKind): MultiPolygon {
  const rect = (x0: number, y0: number, x1: number, y1: number): MultiPolygon => poly([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
  switch (k) {
    case "mitten": return poly(smoothLoop([[-0.32, 0, true], [0.32, 0, true], [0.32, 0.24, true], [0.27, 0.24, true], [0.33, 0.46], [0.5, 0.62], [0.66, 0.8], [0.57, 0.92], [0.42, 0.82], [0.34, 0.72, true],
      [0.33, 0.95], [0.16, 1.14], [-0.1, 1.16], [-0.3, 0.98], [-0.36, 0.64], [-0.27, 0.24, true], [-0.32, 0.24, true]], 10));
    case "stocking": return poly(smoothLoop([[-0.3, 1.1, true], [0.3, 1.1, true], [0.3, 0.86, true], [0.24, 0.86, true], [0.22, 0.55], [0.3, 0.42], [0.55, 0.36], [0.72, 0.22], [0.68, 0.06], [0.5, 0], [0.1, 0],
      [-0.18, 0.1], [-0.24, 0.4], [-0.24, 0.86, true], [-0.3, 0.86, true]], 10));
    case "sweater": {
      const body = unionMany([rect(-0.42, 0, 0.42, 0.9), stroke([0.3, 0.76], [0.74, 0.22], 0.28), stroke([-0.3, 0.76], [-0.74, 0.22], 0.28)]);
      return polygonClipping.difference(body, poly(ellipse(0, 0.92, 0.17, 0.11)));
    }
    case "snowman": return unionMany([poly(ellipse(0, 0.38, 0.38, 0.38)), poly(ellipse(0, 0.92, 0.28, 0.28)), poly(ellipse(0, 1.32, 0.2, 0.2))]);
    case "house": return poly([[-0.5, 0], [0.5, 0], [0.5, 0.6], [0, 1.05], [-0.5, 0.6]]);
    default: return poly(ellipse(0, 0, 1, 1));
  }
}

/** Rohform (beliebiger Maßstab). letter und custom kommen von außen */
export function shapeOutline(k: ShapeKind, points = 5): MultiPolygon {
  switch (k) {
    case "circle": return poly(ellipse(0, 0, 1, 1, 0, 96));
    case "oval": return poly(ellipse(0, 0, 1, 0.65, 0, 96));
    case "triangle": return regular(3);
    case "square": return poly([[0, 0], [1, 0], [1, 1], [0, 1]]);
    case "pentagon": return regular(5);
    case "hexagon": return regular(6);
    case "octagon": return regular(8);
    case "mitten": case "stocking": case "sweater": case "snowman": case "house": return ownShape(k);
    case "star": { const n = Math.round(Math.max(4, Math.min(12, points))); return poly(starPoints(0, 0, n, 1, Math.min(0.72, 0.5 + 0.03 * (n - 5)))); }
    default:
      return ornamentBody({ shape: k as OrnamentShape, size: 100, points: 5, hanger: "none", holeD: 1, topper: "none" } as any).body;
  }
}

/** Form auf Breite w (und Tiefe d; d = 0: Seitenverhältnis behalten) bringen, unten links auf (0, 0) */
export function sizedArea(m: MultiPolygon, w: number, d = 0): MultiPolygon {
  const b = bounds(m);
  const kx = w / Math.max(1e-6, b.x1 - b.x0), ky = d > 0 ? d / Math.max(1e-6, b.y1 - b.y0) : kx;
  return m.map(p => p.map(r => r.map(([x, y]) => [(x - b.x0) * kx, (y - b.y0) * ky] as XY)));
}

// ---------- Hilfen ----------

const ringPts = (r: number[][]): P[] => {
  const q = r.map(([x, y]) => ({ x, y })), a = q[0], z = q[q.length - 1];
  return q.length > 1 && Math.hypot(a.x - z.x, a.y - z.y) < 1e-9 ? q.slice(0, -1) : q;
};
const dist = (a: P, b: P) => Math.hypot(a.x - b.x, a.y - b.y);

/** Bogenlängen einer geschlossenen Linie */
class Arc {
  pts: P[]; cum: number[] = [0]; L = 0;
  constructor(pts: P[]) {
    this.pts = pts;
    for (let i = 0; i < pts.length; i++) { this.L += dist(pts[i], pts[(i + 1) % pts.length]); this.cum.push(this.L); }
  }
  at(s: number): P {
    s = ((s % this.L) + this.L) % this.L;
    let lo = 0, hi = this.pts.length;
    while (hi - lo > 1) { const m = (lo + hi) >> 1; if (this.cum[m] <= s) lo = m; else hi = m; }
    const a = this.pts[lo], b = this.pts[(lo + 1) % this.pts.length], d = this.cum[lo + 1] - this.cum[lo] || 1, f = (s - this.cum[lo]) / d;
    return { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f };
  }
  /** dieselbe Linie, beginnend bei s */
  from(s: number): Arc {
    const start = this.at(s), pts: P[] = [start];
    let i = 0;
    while (i < this.pts.length && this.cum[i + 1] <= s + 1e-9) i++;
    for (let k = 1; k <= this.pts.length; k++) {
      const q = this.pts[(i + k) % this.pts.length];
      if (dist(q, pts[pts.length - 1]) > 1e-6) pts.push(q);
    }
    if (dist(pts[pts.length - 1], start) < 1e-6) pts.pop();
    return new Arc(pts);
  }
}

/** Rechteck-Schlitz um die Strecke a–b, Breite w, um off zur Seite geschoben */
function slotRect(a: P, b: P, w: number, off = 0): P[] {
  const l = dist(a, b) || 1, ux = (b.x - a.x) / l, uy = (b.y - a.y) / l, nx = -uy, ny = ux, r = w / 2;
  const c = (p: P, d: number): P => ({ x: p.x + nx * (d + off), y: p.y + ny * (d + off) });
  return [c(a, -r), c(b, -r), c(b, r), c(a, r)];
}

/** Wo biegt sich die Linie? Abschnitte [von, bis] in Bogenlänge */
function bendSections(arc: Arc, t: number): { flags: boolean[]; ds: number; sections: [number, number][] } {
  const n = Math.min(1600, Math.max(16, Math.ceil(arc.L / 0.5))), ds = arc.L / n, win = Math.max(1.5, t);
  const flags: boolean[] = [];
  for (let i = 0; i < n; i++) {
    const s = i * ds, a = arc.at(s - win), m = arc.at(s), b = arc.at(s + win);
    let d = Math.atan2(b.y - m.y, b.x - m.x) - Math.atan2(m.y - a.y, m.x - a.x);
    d = Math.abs(Math.atan2(Math.sin(d), Math.cos(d)));
    flags.push(d > (3 * Math.PI) / 180);
  }
  const sections: [number, number][] = [];
  for (let i = 0; i < n; i++) if (flags[i]) {
    let j = i; while (j + 1 < n && flags[j + 1]) j++;
    sections.push([i * ds, (j + 1) * ds]); i = j;
  }
  return { flags, ds, sections };
}

/**
 * Flex-Wand entlang einer Linie: EIN Streifen. Der Stoß kommt mitten auf die längste gerade Strecke.
 * Zapfen werden in Biegungen kürzer, damit sie gerade in ihrem geraden Schlitz stecken können.
 */
export function flexWall(loop: P[], Hw: number, t: number, finger: number, ring: number): { panel: Panel; slots: P[][]; info: WallInfo } | null {
  let arc = new Arc(loop);
  const first = bendSections(arc, t);
  // längste gerade Strecke suchen (auch über das Ende hinweg)
  let best = -1, bestS = 0, n = first.flags.length, run = 0;
  for (let i = 0; i < 2 * n; i++) {
    if (first.flags[i % n]) run = 0;
    else { run++; if (run > best && run <= n) { best = run; bestS = (i + 1 - run / 2) * first.ds; } }
  }
  arc = arc.from(bestS);
  const L = arc.L, kd = Math.max(4, 2 * t);
  const start = kd + 2, usable = L - kd - 4, f = Math.max(2 * t, finger);
  const N = Math.floor(usable / (2 * f));
  if (N < 3) return null;
  const tabs: [number, number][] = [], slots: P[][] = [], slotLen: number[] = [];
  for (let i = 0; i < N; i++) {
    const c = start + ((i + 0.5) * usable) / N;
    let len = Math.min(f, (usable / N) * 0.6), sag = 0, mid = arc.at(c), s0 = 0, s1 = 0, A = mid, B = mid;
    for (let k = 0; k < 8; k++) {
      s0 = c - len / 2; s1 = c + len / 2; A = arc.at(s0); B = arc.at(s1);
      const l = dist(A, B) || 1;
      sag = Math.abs(((B.x - A.x) * (mid.y - A.y) - (B.y - A.y) * (mid.x - A.x)) / l);
      if (sag <= 0.25) break;
      len = Math.max(2.5, len * Math.sqrt(0.25 / sag) * 0.98);
      if (len <= 2.5 && k > 2) break;
    }
    if (sag > 0.6) continue;  // scharfer Knick – dort kein Zapfen
    // Schlitz: gerade, so lang wie der Zapfen, Breite + Bogenhöhe (die gerade Sehne liegt etwas neben der Bogenmitte)
    const l = dist(A, B) || 1, off = ((B.x - A.x) * (mid.y - A.y) - (B.y - A.y) * (mid.x - A.x)) / l / 2;
    const k = (s1 - s0) / l, ax = (A.x + B.x) / 2, ay = (A.y + B.y) / 2;
    const a2 = { x: ax + (A.x - ax) * k, y: ay + (A.y - ay) * k }, b2 = { x: ax + (B.x - ax) * k, y: ay + (B.y - ay) * k };
    slots.push(slotRect(a2, b2, t + sag, off));
    slotLen.push(dist(a2, b2));
    tabs.push([s0, s1]);
  }
  if (tabs.length < 3) return null;

  const y0 = t, y1 = t + Hw, H = y1 + (ring ? t : 0);
  // Biegescharnier: etwas breiter als die Biegung; nie in den Verschluss
  const { sections } = bendSections(arc, t);
  const merged: [number, number][] = [];
  for (const [a, b] of sections) {
    const lo = Math.max(kd + 1, a - t), hi = Math.min(L - 1, b + t);
    if (hi - lo < 1) continue;
    const last = merged[merged.length - 1];
    if (last && lo - last[1] < 2 * t) last[1] = hi; else merged.push([lo, hi]);
  }
  const lines = merged.flatMap(([a, b]) => flexCuts(a, b - a, y0, Hw, t));

  // Puzzle-Verschluss wie bei der runden Kiste
  const hw = kd * 1.3, nw = kd * 0.75, free = Hw - 4;
  const nK = Math.max(1, Math.min(4, Math.floor(free / (2.6 * hw))));
  const knobs = Array.from({ length: nK }, (_, i) => y0 + 2 + (free * (i + 0.5)) / nK);
  const pts: P[] = [{ x: 0, y: y0 }];
  for (const [a, b] of tabs) pts.push({ x: a, y: y0 }, { x: a, y: 0 }, { x: b, y: 0 }, { x: b, y: y0 });
  pts.push({ x: L, y: y0 });
  for (const yc of knobs) pts.push({ x: L, y: yc - nw / 2 }, { x: L + kd, y: yc - hw / 2 }, { x: L + kd, y: yc + hw / 2 }, { x: L, y: yc + nw / 2 });
  pts.push({ x: L, y: y1 });
  if (ring) for (const [a, b] of [...tabs].reverse()) pts.push({ x: b, y: y1 }, { x: b, y: H }, { x: a, y: H }, { x: a, y: y1 });
  pts.push({ x: 0, y: y1 });
  for (const yc of [...knobs].reverse()) pts.push({ x: 0, y: yc + nw / 2 }, { x: kd, y: yc + hw / 2 }, { x: kd, y: yc - hw / 2 }, { x: 0, y: yc - nw / 2 });
  const panel: Panel = { name: "flexWall", w: L + kd, h: H, pts, lines, wrap: { loop: arc.pts, z0: 0, z1: H } };
  return { panel, slots, info: { loop: arc.pts, length: L, tabs: tabs.length, tabLen: tabs.map(([a, b]) => b - a), slotLen } };
}

/** Umrisse in Einstellungen speichern (Edit with generator) – gerundet und vereinfacht, damit es klein bleibt */
export function packArea(m: MultiPolygon, maxPts = 700): number[][][] {
  const rings = m.flatMap(p => p.map(ringPts));
  const total = rings.reduce((a, r) => a + r.length, 0);
  let tol = 0.02;
  let out = rings;
  for (let k = 0; k < 12 && out.reduce((a, r) => a + r.length, 0) > maxPts && total > maxPts; k++) { tol *= 1.8; out = rings.map(r => simplifyPolygon(r, tol)); }
  return out.map(r => r.map(q => [Math.round(q.x * 100) / 100, Math.round(q.y * 100) / 100]));
}

/** Gespeicherten Umriss prüfen und wieder zu einer Fläche machen (kann aus einer fremden Projektdatei stammen) */
export function unpackArea(raw: unknown): MultiPolygon {
  if (!Array.isArray(raw)) return [];
  const rings: Polygon[] = [];
  for (const r of raw.slice(0, 60)) {
    if (!Array.isArray(r)) continue;
    const pts = r.filter(q => Array.isArray(q) && Number.isFinite(q[0]) && Number.isFinite(q[1])).slice(0, 2000).map(q => [q[0], q[1]] as XY);
    if (pts.length >= 3) rings.push([[...pts, pts[0]]]);
  }
  if (!rings.length) return [];
  try { return rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)); } catch { return []; }
}
