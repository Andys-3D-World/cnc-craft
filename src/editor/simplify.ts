/**
 * FORM VEREINFACHEN: Punkte einsparen, ohne die Form über die Toleranz hinaus zu verändern (Tests in tests/simplify.test.ts).
 *
 * Douglas-Peucker: Ein Punkt fällt nur weg, wenn er näher als die Toleranz an der neuen Geraden liegt. Da die alte Kontur
 * zwischen zwei Punkten immer eine Strecke ist, bleibt die ganze Linie im Toleranz-Schlauch, nicht nur ihre Punkte.
 * Echte Ecken werden immer behalten. Geschlossene Formen bleiben geschlossen und behalten mindestens 3 Punkte.
 * Bögen entstehen hier nicht: das macht auf Wunsch die Bogen-Glättung beim G-Code (arcFit.ts).
 * Gerechnet wird nur in Rust (src-tauri/src/pathops.rs).
 */
import { path, pathOpNow } from "./pathOpsRust.ts";

export interface P { x: number; y: number }

/** Vereinfachen – rechnet nur Rust (pathops.rs, sofort als WebAssembly) */
export const simplifyPath = (pts: P[], closed: boolean, tol: number): P[] =>
  pathOpNow<P[][]>({ op: "simplify", list: [path({ pts, closed })], tol })[0];
