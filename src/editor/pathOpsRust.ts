/**
 * PFAD-WERKZEUGE GEGEN RUST PRÜFEN (src-tauri/src/pathops.rs)
 *
 * Doppelte entfernen, Vereinfachen, Perforieren, Verteilen auf einer Strecke, Verbinden, Auflösen, Strecken und
 * Vektoren schließen rechnet Rust im Hintergrund ein zweites Mal; das Fenster vergleicht. Was in die Zeichnung kommt,
 * bestimmt weiter das TypeScript. Formen gehen als Stelle in der Liste hin und zurück, Punkte nur mit x und y.
 * Die Zusammenfassungen hier nutzt auch der Test (tests/pathOpsRust.test.ts).
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import { rustNow } from "../wasm/rustNow.ts";
import type { DedupeItem, DedupeResult } from "./dedupe.ts";
import type { JoinResult } from "../joinPaths.ts";
import type { Chain } from "./joinExplode.ts";
import type { PathSpot } from "./perforate.ts";

interface XY { x: number; y: number }
const xy = (p: XY) => ({ x: p.x, y: p.y });
export const pts = (list: XY[]) => list.map(xy);
export const path = (q: { pts: XY[]; closed?: boolean }) => ({ pts: pts(q.pts), closed: !!q.closed });

/** Stelle jeder Form in der Liste, die nach Rust geht */
const indexOf = <T>(refs: T[]) => { const m = new Map<T, number>(); refs.forEach((r, i) => { if (!m.has(r)) m.set(r, i); }); return (r: T) => m.get(r) ?? -1; };

export const dedupeSummary = <T>(items: DedupeItem<T>[], r: DedupeResult<T>) => {
  const at = indexOf(items.map(i => i.ref));
  return { removeWhole: r.removeWhole.map(at), trims: r.trims.map(x => ({ ref: at(x.ref), keep: x.keep.map(s => ({ from: s.from, to: s.to })) })), removed: r.removed.map(path) };
};
export const chainsSummary = <T>(refs: T[], r: JoinResult<T>) => {
  const at = indexOf(refs);
  return { closed: r.closed.map(c => ({ pts: pts(c.pts), from: c.from.map(at) })), left: r.left.map(l => ({ from: l.from.map(at), gap: l.gap })) };
};
export const joinOpenSummary = <T>(refs: T[], r: Chain<T>[]) => {
  const at = indexOf(refs);
  return r.map(c => ({ pts: pts(c.pts), closed: c.closed, from: c.from.map(at) }));
};
export const spotsSummary = (r: PathSpot[]) => r.map(s => ({ x: s.x, y: s.y, angle: s.angle }));

/**
 * Rusts Antwort auf joinChains taugt: jede Form höchstens einmal und nur Stellen aus der Liste, Punkte endlich.
 * n = Länge der Liste
 */
export function chainsOk(x: any, n: number): boolean {
  if (!x || !Array.isArray(x.closed) || !Array.isArray(x.left)) return false;
  const seen = new Set<number>();
  const idx = (i: unknown) => Number.isInteger(i) && (i as number) >= 0 && (i as number) < n && !seen.has(i as number) && !!seen.add(i as number);
  const fin = (v: unknown) => typeof v === "number" && Number.isFinite(v);
  return x.closed.every((c: any) => c && Array.isArray(c.from) && c.from.length && c.from.every(idx) && Array.isArray(c.pts) && c.pts.length >= 3 && c.pts.every((p: any) => p && fin(p.x) && fin(p.y)))
    && x.left.every((l: any) => l && Array.isArray(l.from) && l.from.length && l.from.every(idx) && fin(l.gap));
}

/** Auftrag wie `pathops::Job` in Rust; `want` = Zusammenfassung des TypeScript-Ergebnisses */
export function checkPathOp(job: Record<string, unknown> & { op: string }, want: unknown) {
  if (importInApp()) checkImport("path_op_check", { job }, want);
}

/** Auftrag sofort in Rust (WebAssembly); ohne Antwort ein Fehler – das Fenster rechnet diese Werkzeuge nicht mehr selbst */
export function pathOpNow<T>(job: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("path_op_check", { job });
  if (r === null) throw new Error(`path_op_check ${job.op}: Rust (WebAssembly) is not available`);
  return r;
}
