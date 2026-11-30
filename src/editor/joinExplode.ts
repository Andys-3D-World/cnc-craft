/**
 * VERBINDEN, AUFLÖSEN, STRECKEN – gerechnet nur in Rust (src-tauri/src/pathops.rs). Befehle: commands.ts / cmdLine.ts
 *
 *   Verbinden (Join)   offene Linien, deren Enden sich treffen (Abstand ≤ tol), werden zu einem Linienzug; treffen sich
 *                      Anfang und Ende des Zugs, ist er geschlossen. Was nicht passt, bleibt, wie es ist.
 *   Auflösen (Explode) ein Linienzug wird in seine einzelnen Strecken zerlegt.
 *   Strecken (Stretch) alle Punkte in einem Rechteck wandern um (dx, dy), die anderen bleiben – Formen werden länger/kürzer.
 */
import { path, pathOpNow, pts } from "./pathOpsRust.ts";

export interface P { x: number; y: number }
export interface Chain<T> { pts: P[]; closed: boolean; from: T[] }

/** Offene Wege zu Ketten verbinden (Reihenfolge und Richtung werden passend gedreht) – rechnet nur Rust (pathops.rs) */
export function joinOpen<T>(items: { ref: T; pts: P[] }[], tol: number): Chain<T>[] {
  const r = pathOpNow<{ pts: P[]; closed: boolean; from: number[] }[]>({ op: "joinOpen", items: items.map(i => pts(i.pts)), tol });
  return r.map(c => ({ pts: c.pts, closed: c.closed, from: c.from.map(i => items[i].ref) }));
}

/** Linienzug in einzelne Strecken zerlegen (doppelte Punkte fallen weg) – rechnet nur Rust (pathops.rs) */
export const explodePath = (p: P[], closed: boolean): [P, P][] => pathOpNow<[P, P][][]>({ op: "explode", list: [path({ pts: p, closed })] })[0];

export interface Box { x0: number; y0: number; x1: number; y1: number }
export const inBox = (p: P, b: Box) => p.x >= Math.min(b.x0, b.x1) && p.x <= Math.max(b.x0, b.x1) && p.y >= Math.min(b.y0, b.y1) && p.y <= Math.max(b.y0, b.y1);

/** Punkte im Rechteck um (dx, dy) schieben; null = kein Punkt drin – rechnet nur Rust (pathops.rs) */
export const stretchPoints = (p: P[], box: Box, dx: number, dy: number): P[] | null =>
  pathOpNow<(P[] | null)[]>({ op: "stretch", list: [pts(p)], box, dx, dy })[0];

/** Skalieren mit Bezugsmaß: Faktor aus alter und neuer Länge (null = ungültig) */
export function refFactor(refLen: number, newLen: number): number | null {
  return refLen > 1e-12 && newLen > 0 && Number.isFinite(refLen) && Number.isFinite(newLen) ? newLen / refLen : null;
}

/** Ortho: Punkt waagerecht oder senkrecht zum Bezugspunkt ausrichten (je nachdem, was näher liegt) */
export function orthoPoint(from: P, p: P): P {
  return Math.abs(p.x - from.x) >= Math.abs(p.y - from.y) ? { x: p.x, y: from.y } : { x: from.x, y: p.y };
}
