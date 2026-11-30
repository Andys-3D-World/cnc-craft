/**
 * BÉZIER-KURVEN: Knoten → Punkte rechnet nur Rust (src-tauri/src/editmath.rs); hier bleiben die kleinen Helfer fürs
 * Zeichnen und Anfassen der Knoten (bezier.ts).
 */
import { type Pt } from "../shapeTransform.ts";
import { flattenNow } from "./editMathRust.ts";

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

/** Knoten → Punkte (gerade Abschnitte = 1 Strecke, Kurven fein genug für ~0,02 mm) – rechnet nur Rust (editmath.rs) */
export const flatten = (n: BezNode[], closed: boolean): Pt[] => flattenNow(n, closed);
