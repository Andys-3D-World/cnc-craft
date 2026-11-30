/**
 * BEARBEITEN-RECHNUNGEN GEGEN RUST PRÜFEN (src-tauri/src/editmath.rs)
 *
 * Bézier-Knoten → Punkte (nach dem Zeichnen einer Kurve und nach dem Ziehen eines Knotens), gleichmäßig Verteilen, Print & Cut
 * und schiefe Platte ausrichten rechnet Rust im Hintergrund ein zweites Mal; das Fenster vergleicht. Was in die Zeichnung kommt, bestimmt weiter das
 * TypeScript. Die Zusammenfassungen hier nutzt auch der Test (tests/editMathRust.test.ts).
 */
import { checkImport, importInApp, readInRust } from "../importers/importRust.ts";
import { newId } from "../shapeTransform.ts";
import { rustNow } from "../wasm/rustNow.ts";

/** Sofort in Rust (editmath.rs als WebAssembly); ohne Rust oder bei unbrauchbarer Antwort rechnet das Fenster (ts) */
export function editMathNow<T>(job: Record<string, unknown> & { op: string }, ts: () => T, ok: (r: any) => boolean): T {
  const r = rustNow<T>("edit_math_check", { job });
  return r !== null && ok(r) ? r : ts();
}
export const okXY = (v: unknown) => Array.isArray(v) && v.every(q => q && Number.isFinite(q.x) && Number.isFinite(q.y));

/** Nur in Rust (editmath.rs als WebAssembly, Antwort verpackt); ohne Antwort ein Fehler – das Fenster rechnet nicht selbst */
export function editMathOnly<T>(job: Record<string, unknown> & { op: string }): T {
  const w = rustNow<{ r: T }>("edit_math_wrapped", { job });
  if (!w || typeof w !== "object" || !("r" in w)) throw new Error(`edit_math_wrapped ${job.op}: Rust (WebAssembly) is not available`);
  return w.r;
}

/** Bézier-Knoten → Punkte: nur in Rust */
export const flattenNow = (nodes: BezNode[], closed: boolean): { x: number; y: number }[] =>
  editMathOnly({ op: "flatten", nodes: nodesForRust(nodes), closed });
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

export type PartGroups = { groups: (number | null | "same")[]; parts: number };

/**
 * Teile erkennen: in der App rechnet Rust (editmath.rs, partGroups) auf einer Kopie der Formen (lange Texte wie Bilddaten
 * weggelassen) und gibt je Form die neue Gruppe (Nummer nach erstem Auftreten), null = Gruppe entfernt, "same" = unverändert;
 * das wird übernommen (applyPartGroups). Ohne Rust teilt das Fenster selbst (run = assignPartGroups).
 */
export async function checkedPartGroups(list: any[], run: (l: any[]) => number): Promise<number> {
  if (!importInApp()) return run(list); // run = assignPartGroups (rechnet ebenfalls in Rust, im Fenster)
  const snap = list.map(s => Object.fromEntries(Object.entries(s).filter(([, v]) => !(typeof v === "string" && v.length > 10000))));
  const r = await readInRust<PartGroups | null>("edit_math_check", { job: { op: "partGroups", shapes: JSON.parse(JSON.stringify(snap)) } }, () => null,
    { usable: x => !!x && Array.isArray(x.groups) && x.groups.length === list.length && Number.isFinite(x.parts) });
  if (!r) return run(list);
  applyPartGroups(list, r);
  return r.parts;
}

/** die Antwort übernehmen: je Nummer eine neue Gruppe „part-…“, null = ohne Gruppe, "same" = bleibt */
export function applyPartGroups(list: any[], r: PartGroups): void {
  const ids = new Map<number, string>();
  r.groups.forEach((g, k) => {
    if (g === "same") return;
    if (g === null) { delete list[k].groupId; return; }
    if (!ids.has(g)) ids.set(g, "part-" + newId());
    list[k].groupId = ids.get(g);
  });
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

/** Teile erkennen sofort in Rust (WebAssembly): neue Gruppen in die Formen schreiben, Anzahl der Teile zurück */
export function partGroupsNow(list: any[]): number {
  const snap = list.map(s => Object.fromEntries(Object.entries(s).filter(([, v]) => !(typeof v === "string" && v.length > 10000))));
  const r = editMathOnly<PartGroups>({ op: "partGroups", shapes: JSON.parse(JSON.stringify(snap)) });
  if (!r || !Array.isArray(r.groups) || r.groups.length !== list.length) throw new Error("edit_math partGroups: answer does not fit");
  applyPartGroups(list, r);
  return r.parts;
}
