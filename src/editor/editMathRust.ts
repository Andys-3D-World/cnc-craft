/**
 * BEARBEITEN-RECHNUNGEN GEGEN RUST PRÜFEN (src-tauri/src/editmath.rs)
 *
 * Bézier-Knoten → Punkte (nach dem Zeichnen einer Kurve und nach dem Ziehen eines Knotens), gleichmäßig Verteilen, Print & Cut
 * und schiefe Platte ausrichten rechnet Rust im Hintergrund ein zweites Mal; das Fenster vergleicht. Was in die Zeichnung kommt, bestimmt weiter das
 * TypeScript. Die Zusammenfassungen hier nutzt auch der Test (tests/editMathRust.test.ts).
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import type { BezNode } from "./bezierCore.ts";
import { applyFit, fitProblem, orderMarks, plateFit, plateProblem, twoPointFit, type TwoPointFit } from "./printCut.ts";

interface XY { x: number; y: number }
const xy = (p: XY) => ({ x: p.x, y: p.y });

export const nodesForRust = (n: BezNode[]) => n.map(k => ({ x: k.x, y: k.y, ...(k.hi ? { hi: xy(k.hi) } : {}), ...(k.ho ? { ho: xy(k.ho) } : {}) }));
export const pointsSummary = (pts: XY[]) => pts.map(xy);

const fitSummary = (f: TwoPointFit) => ({ angle: f.angle, center: xy(f.center), dx: f.dx, dy: f.dy, lengthA: f.lengthA, lengthB: f.lengthB, lengthError: f.lengthError });
/** Print & Cut wie im Fenster: Marken ordnen, ausrichten, prüfen, Probepunkte umrechnen */
export function printCutSummary(marks: [XY, XY], b1: XY, b2: XY, unitsPerMm: number, probe: XY[]) {
  const [m1, m2] = orderMarks({ ...xy(marks[0]), k: 0 }, { ...xy(marks[1]), k: 1 });
  const f = twoPointFit(m1, m2, b1, b2);
  return { order: [m1.k, m2.k], fit: fitSummary(f), problem: fitProblem(f, unitsPerMm), moved: probe.map(q => xy(applyFit(f, q))) };
}
export function plateSummary(c: XY, e: XY, unitsPerMm: number, probe: XY[]) {
  const f = plateFit(c, e);
  return { fit: fitSummary(f), problem: plateProblem(f, unitsPerMm), moved: probe.map(q => xy(applyFit(f, q))) };
}

/**
 * Teile erkennen (parts.ts) und dabei mit Rust vergleichen: vorher eine Kopie der Formen (lange Texte wie Bilddaten
 * weggelassen), nachher je Form die neue Gruppe (Nummer nach erstem Auftreten), null = Gruppe entfernt, "same" = unverändert.
 */
export function checkedPartGroups(list: any[], run: (l: any[]) => number): number {
  if (!importInApp()) return run(list);
  const before = list.map(s => s.groupId);
  const snap = list.map(s => Object.fromEntries(Object.entries(s).filter(([, v]) => !(typeof v === "string" && v.length > 10000))));
  const job = { op: "partGroups", shapes: JSON.parse(JSON.stringify(snap)) };
  const parts = run(list);
  checkEditMath(job, { groups: partSummary(before, list.map(s => s.groupId)), parts });
  return parts;
}
export function partSummary(before: unknown[], after: unknown[]): (number | null | "same")[] {
  const seen = new Map<unknown, number>();
  return after.map((g, k) => {
    if (g === before[k]) return "same";
    if (g === undefined) return null;
    if (!seen.has(g)) seen.set(g, seen.size);
    return seen.get(g)!;
  });
}

/** Auftrag wie `editmath::Job` in Rust; `want` = Zusammenfassung des TypeScript-Ergebnisses */
export function checkEditMath(job: Record<string, unknown> & { op: string }, want: unknown) {
  if (importInApp()) checkImport("edit_math_check", { job }, want);
}
