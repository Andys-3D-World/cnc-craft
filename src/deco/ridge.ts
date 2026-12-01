/**
 * ERHABENE SCHRIFT MIT GRAT – Innenabstand und Tiefe rechnet nur Rust (deco.rs, ridge_check); hier der Rest
 *
 * Der V-Stichel fährt mit der Spitze genau auf dem Umriss, auf der Tiefe des Grundes. Seine Flanke schneidet dabei ein
 * „Dach“: Im Abstand d vom Rand steht das Material um d / tan(halber Winkel) höher, in der Mitte treffen sich die Flächen
 * zum Grat. Der Grund ringsum wird vorher mit einem Schaftfräser auf dieselbe Tiefe geräumt.
 */
export interface Pt { x: number; y: number }
import { pointInPoly } from "../polyOffset.ts";

/** Verschachtelung je Kontur: gerade = Buchstabe, ungerade = Loch darin */
export function nesting(loops: Pt[][]): number[] {
  return loops.map((l, i) => loops.reduce((n, o, j) => n + (j !== i && pointInPoly(l[0].x, l[0].y, o) ? 1 : 0), 0));
}


export interface RidgeOpts { angle: number; tipDia: number; toolDia: number; maxDepth: number }
export interface RidgePlan { depth: number; full: number; flat: number; coneLimit: boolean }

/** Höhe der Fläche im Abstand d vom Rand (0 = Oberseite) */
export function ridgeHeight(d: number, depth: number, o: Pick<RidgeOpts, "angle" | "tipDia">): number {
  const tan = Math.tan(Math.max(10, Math.min(170, o.angle)) / 2 * Math.PI / 180);
  return Math.min(0, -depth + Math.max(0, d - Math.max(0, o.tipDia) / 2) / tan);
}
