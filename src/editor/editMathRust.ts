/**
 * BEARBEITEN-RECHNUNGEN GEGEN RUST PRÜFEN (src-tauri/src/editmath.rs)
 *
 * Bézier-Knoten → Punkte (nach dem Zeichnen einer Kurve und nach dem Ziehen eines Knotens) und gleichmäßig Verteilen
 * rechnet Rust im Hintergrund ein zweites Mal; das Fenster vergleicht. Was in die Zeichnung kommt, bestimmt weiter das
 * TypeScript. Die Zusammenfassungen hier nutzt auch der Test (tests/editMathRust.test.ts).
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import type { BezNode } from "./bezierCore.ts";

interface XY { x: number; y: number }
const xy = (p: XY) => ({ x: p.x, y: p.y });

export const nodesForRust = (n: BezNode[]) => n.map(k => ({ x: k.x, y: k.y, ...(k.hi ? { hi: xy(k.hi) } : {}), ...(k.ho ? { ho: xy(k.ho) } : {}) }));
export const pointsSummary = (pts: XY[]) => pts.map(xy);

/** Auftrag wie `editmath::Job` in Rust; `want` = Zusammenfassung des TypeScript-Ergebnisses */
export function checkEditMath(job: Record<string, unknown> & { op: string }, want: unknown) {
  if (importInApp()) checkImport("edit_math_check", { job }, want);
}
