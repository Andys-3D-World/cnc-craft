/**
 * BÉZIER-KURVEN RECHNEN (ohne Oberfläche): Knoten → Punkte. Aus bezier.ts unverändert hierher verschoben, damit Test und
 * Rust-Zwilling (src-tauri/src/editmath.rs) es ohne Fenster rechnen.
 */
import { MM_TO_PIXEL, type Pt } from "../shapeTransform.ts";

export interface BezNode { x: number; y: number; hi?: Pt; ho?: Pt; smooth?: boolean }

export const cubic = (a: Pt, b: Pt, c: Pt, d: Pt, t: number): Pt => {
  const u = 1 - t;
  return { x: u * u * u * a.x + 3 * u * u * t * b.x + 3 * u * t * t * c.x + t * t * t * d.x, y: u * u * u * a.y + 3 * u * u * t * b.y + 3 * u * t * t * c.y + t * t * t * d.y };
};

/** Kontrollpunkte des Abschnitts i → i+1 */
export function segment(n: BezNode[], i: number): [Pt, Pt, Pt, Pt] {
  const a = n[i], b = n[(i + 1) % n.length];
  return [a, a.ho || a, b.hi || b, b];
}
export const segCount = (n: BezNode[], closed: boolean) => (closed ? n.length : n.length - 1);
export const isStraight = (n: BezNode[], i: number) => !n[i].ho && !n[(i + 1) % n.length].hi;

/** Knoten → Punkte (gerade Abschnitte = 1 Strecke, Kurven fein genug für ~0,02 mm) */
export function flatten(n: BezNode[], closed: boolean): Pt[] {
  const out: Pt[] = [{ x: n[0].x, y: n[0].y }];
  const tol = 0.02 * MM_TO_PIXEL;
  for (let i = 0; i < segCount(n, closed); i++) {
    const [a, b, c, d] = segment(n, i);
    let steps = 1;
    if (!isStraight(n, i)) {
      const len = Math.hypot(b.x - a.x, b.y - a.y) + Math.hypot(c.x - b.x, c.y - b.y) + Math.hypot(d.x - c.x, d.y - c.y);
      steps = Math.max(6, Math.min(400, Math.ceil(Math.sqrt(len / tol) * 1.5)));
    }
    for (let k = 1; k <= steps; k++) out.push(cubic(a, b, c, d, k / steps));
  }
  if (closed) out.pop(); // letzter = erster Punkt
  return out;
}
