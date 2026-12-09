// The tests' own reference formulas (not the program's code): the program works these out only in Rust (nameconnect.rs,
// milllead.rs, joints.rs, boxgen.rs, birdhouse.rs). The tests use them as an independent check of Rust's shapes; they are
// the former window copies (removed from src/ on 1.12.2026), so the pinned fixtures stay as they were.
import type { MultiPolygon } from "polygon-clipping";
import type { BirdhouseOptions } from "../src/birdhouse.ts";

type XY = [number, number];
type P = { x: number; y: number };
const ringArea = (r: XY[]) => { let a = 0; for (let i = 0, j = r.length - 1; i < r.length; j = i++) a += r[j][0] * r[i][1] - r[i][0] * r[j][1]; return a / 2; };

/** Punkt in Fläche (Gerade/Ungerade über alle Ringe) */
export function inRegion(m: MultiPolygon, x: number, y: number): boolean {
  let n = 0;
  for (const poly of m) for (const r of poly) {
    let inside = false;
    for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
      const [xi, yi] = r[i], [xj, yj] = r[j];
      if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
    }
    if (inside) n++;
  }
  return n % 2 === 1;
}

/** Kleinster Abstand eines Punktes zu einem Linienzug */
export function distToPath(p: P, path: P[], closed: boolean): number {
  let best = Infinity;
  const m = path.length;
  for (let i = 0; i < (closed ? m : m - 1); i++) {
    const a = path[i], b = path[(i + 1) % m], dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
    const f = l2 > 1e-12 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
    best = Math.min(best, Math.hypot(a.x + dx * f - p.x, a.y + dy * f - p.y));
  }
  return best;
}

/**
 * Innenecken (Material-Seite > 180°) einer Kontur. `hole`: die Kontur ist ein Loch (Material liegt außen).
 * `minTurn`: nur Ecken mit mindestens diesem Knick (°) – flache Ecken eines Bogens zählen dann nicht.
 */
export function concaveCorners(ring: XY[], hole = false, minTurn = 0): { p: XY; e1: XY; e2: XY }[] {
  const pts = ring.slice(0, -1);
  const ccw = (ringArea(ring) > 0 ? 1 : -1) * (hole ? -1 : 1);
  const lim = Math.sin(minTurn * Math.PI / 180);
  const out: { p: XY; e1: XY; e2: XY }[] = [];
  for (let i = 0; i < pts.length; i++) {
    const a = pts[(i - 1 + pts.length) % pts.length], p = pts[i], b = pts[(i + 1) % pts.length];
    const n1 = Math.hypot(a[0] - p[0], a[1] - p[1]), n2 = Math.hypot(b[0] - p[0], b[1] - p[1]);
    if (n1 < 1e-9 || n2 < 1e-9) continue;
    const cr = ((p[0] - a[0]) * (b[1] - p[1]) - (p[1] - a[1]) * (b[0] - p[0])) / (n1 * n2);
    const dot = ((p[0] - a[0]) * (b[0] - p[0]) + (p[1] - a[1]) * (b[1] - p[1])) / (n1 * n2);
    const sharp = dot < 0 || Math.abs(cr) >= lim; // Knick über 90° oder mindestens minTurn
    if (cr * ccw < -1e-9 && sharp) out.push({ p, e1: [(a[0] - p[0]) / n1, (a[1] - p[1]) / n1], e2: [(b[0] - p[0]) / n2, (b[1] - p[1]) / n2] });
  }
  return out;
}

/**
 * Klappdeckel: Achse in der Mitte der Deckelplatte, Abstand a von der Kante zur Wand. Beim Schwenken läuft die Deckel-Ecke auf einem
 * Kreis mit Radius reach – die Luft zur Wand (gap) muss größer sein als reach - a, sonst klemmt der Deckel.
 */
export function hingeAxis(t: number) {
  const a = 2.5 * t, reach = Math.hypot(a, t / 2);
  return { a, reach, gap: Math.max(0.3, reach - a + 0.15), earW: 0.8 * t };
}

/** Abgeleitete Maße: Außenbreite W, Außentiefe D, Traufhöhe Hs, Firsthöhe Zr, Versatz der Klappe s */
export function birdDims(o: BirdhouseOptions) {
  const t = Math.max(0.5, o.t);
  const a = (Math.max(15, Math.min(65, o.pitch)) * Math.PI) / 180;
  const s = o.door && o.kind !== "ornament" ? Math.max(4, t) : 0; // Klappe sitzt so weit hinter der Vorderkante der Seitenwände
  const W = o.w + 2 * t, D = o.d + 2 * t + s, Hs = o.h + t;
  const Zr = Hs + (W / 2) * Math.tan(a);
  const ov = Math.max(0, o.overhang);
  const pinD = Math.max(1.5, Math.min(4, t * 0.6));     // Stifte der Klappe (Nagel/Draht)
  return { t, a, s, W, D, Hs, Zr, ov, pinD };
}

/** Punkt in einem Ring (Gerade/Ungerade), für die Ausschnitte der Schablonen-Stege */
export function insideRing(p: XY, r: XY[]): boolean {
  let c = false;
  for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
    const a = r[i], b = r[j];
    if ((a[1] > p[1]) !== (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) c = !c;
  }
  return c;
}

/** Liegt der Punkt im Vieleck? (gerade/ungerade; früher in src/polyOffset.ts, nur die Tests brauchen es) */
export function pointInPoly(px: number, py: number, poly: { x: number; y: number }[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const xi = poly[i].x, yi = poly[i].y, xj = poly[j].x, yj = poly[j].y;
    if (((yi > py) !== (yj > py)) && (px < ((xj - xi) * (py - yi)) / (yj - yi) + xi)) inside = !inside;
  }
  return inside;
}

// ---- 9.12.2026: small helpers that only the tests still used ----
/** box around an area */
export function bounds(m: MultiPolygon) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const poly of m) for (const [x, y] of poly[0] || []) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  return { x0, y0, x1, y1 };
}
export const scaleArea = (m: MultiPolygon, k: number): MultiPolygon => m.map(p => p.map(r => r.map(([x, y]) => [x * k, y * k] as XY)));
type ScoreLine = { pts: XY[]; closed: boolean };
export const scaleLines = (l: ScoreLine[], k: number): ScoreLine[] => l.map(s => ({ closed: s.closed, pts: s.pts.map(([x, y]) => [x * k, y * k] as XY) }));
export const holeMargin = (r: number) => Math.max(1.5, r * 0.8);
export const decoSize = (o: { size: number }) => ({ s: Math.max(4, o.size * 0.11), web: Math.max(1.5, o.size * 0.025) });
/** area of a polygon, > 0 = counterclockwise */
export function polygonArea(pts: P[]): number {
  let a = 0;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) a += pts[j].x * pts[i].y - pts[i].x * pts[j].y;
  return a / 2;
}
/** largest distance of an outline to its simplified copy (samples points on every piece) */
function segDistance(q: P, a: P, b: P): number {
  const dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
  if (l2 < 1e-18) return Math.hypot(q.x - a.x, q.y - a.y);
  const u = Math.max(0, Math.min(1, ((q.x - a.x) * dx + (q.y - a.y) * dy) / l2));
  return Math.hypot(a.x + u * dx - q.x, a.y + u * dy - q.y);
}
export function maxDeviation(original: P[], simplified: P[], closed: boolean, samples = 8): number {
  const seg = closed ? [...simplified, simplified[0]] : simplified;
  const src = closed ? [...original, original[0]] : original;
  let worst = 0;
  for (let i = 0; i < src.length - 1; i++) {
    for (let k = 0; k <= samples; k++) {
      const u = k / samples;
      const q = { x: src[i].x + (src[i + 1].x - src[i].x) * u, y: src[i].y + (src[i + 1].y - src[i].y) * u };
      let best = Infinity;
      for (let j = 0; j < seg.length - 1; j++) best = Math.min(best, segDistance(q, seg[j], seg[j + 1]));
      worst = Math.max(worst, best);
    }
  }
  return worst;
}
