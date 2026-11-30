/**
 * FORM VEREINFACHEN: Punkte einsparen, ohne die Form über die Toleranz hinaus zu verändern (Tests in tests/simplify.test.ts).
 *
 * Douglas-Peucker: Ein Punkt fällt nur weg, wenn er näher als die Toleranz an der neuen Geraden liegt. Da die alte Kontur
 * zwischen zwei Punkten immer eine Strecke ist, bleibt die ganze Linie im Toleranz-Schlauch, nicht nur ihre Punkte.
 * Echte Ecken werden immer behalten. Geschlossene Formen bleiben geschlossen und behalten mindestens 3 Punkte.
 * Bögen entstehen hier nicht: das macht auf Wunsch die Bogen-Glättung beim G-Code (arcFit.ts).
 * Gerechnet wird nur in Rust (src-tauri/src/pathops.rs); maxDeviation misst nur nach (für die Tests).
 */
import { path, pathOpNow } from "./pathOpsRust.ts";

export interface P { x: number; y: number }

/** Ab diesem Knick (Grad) gilt ein Punkt als echte Ecke */
export const CORNER_DEG = 30;

function segDistance(q: P, a: P, b: P): number {
  const dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
  if (l2 < 1e-18) return Math.hypot(q.x - a.x, q.y - a.y);
  const u = Math.max(0, Math.min(1, ((q.x - a.x) * dx + (q.y - a.y) * dy) / l2));
  return Math.hypot(a.x + u * dx - q.x, a.y + u * dy - q.y);
}

/** Vereinfachen – rechnet nur Rust (pathops.rs, sofort als WebAssembly) */
export const simplifyPath = (pts: P[], closed: boolean, tol: number): P[] =>
  pathOpNow<P[][]>({ op: "simplify", list: [path({ pts, closed })], tol })[0];

/** Größter Abstand der alten Kontur zur neuen (zum Prüfen, auch zwischen den Punkten) */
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
