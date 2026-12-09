/**
 * VERBINDEN, AUFLÖSEN, STRECKEN – gerechnet nur in Rust (src-tauri/src/pathops.rs). Befehle: commands.ts / cmdLine.ts
 *
 *   Verbinden (Join)   offene Linien, deren Enden sich treffen (Abstand ≤ tol), werden zu einem Linienzug; treffen sich
 *                      Anfang und Ende des Zugs, ist er geschlossen. Was nicht passt, bleibt, wie es ist.
 *   Auflösen (Explode) ein Linienzug wird in seine einzelnen Strecken zerlegt.
 *   Strecken (Stretch) alle Punkte in einem Rechteck wandern um (dx, dy), die anderen bleiben – Formen werden länger/kürzer.
 */
import { path, pathOpNow, pts } from "./pathOpsRust.ts";
import { rustNow } from "../wasm/rustNow.ts";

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
/** für JSON: eine Zahl, die keine endliche ist, als Text (wie String()) – Rust liest sie mit Number() wie das Fenster */
const plain = (v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? String(v) : v);
const warned = new Set<string>();
const noAnswer = (name: string) => { if (!warned.has(name)) { warned.add(name); console.warn(`${name}: no usable answer from Rust (WebAssembly)`); } };

/** Liegt der Punkt im Rechteck (Rand zählt mit)? Sagt nur Rust (pathops.rs); ohne Antwort nein – dann wird nichts gestreckt */
export function inBox(p: P, b: Box): boolean {
  let r: unknown = null;
  try { r = rustNow<boolean>("path_op_check", { job: { op: "inBox", p: { x: plain(p?.x), y: plain(p?.y) }, box: { x0: plain(b?.x0), y0: plain(b?.y0), x1: plain(b?.x1), y1: plain(b?.y1) } } }); } catch { r = null; }
  if (typeof r === "boolean") return r;
  noAnswer("inBox");
  return false;
}

/** Punkte im Rechteck um (dx, dy) schieben; null = kein Punkt drin – rechnet nur Rust (pathops.rs) */
export const stretchPoints = (p: P[], box: Box, dx: number, dy: number): P[] | null =>
  pathOpNow<(P[] | null)[]>({ op: "stretch", list: [pts(p)], box, dx, dy })[0];

/** Ortho: Punkt waagerecht oder senkrecht zum Bezugspunkt ausrichten (je nachdem, was näher liegt) – welche Richtung, sagt nur
 *  Rust (editmath.rs); ohne Antwort bleibt der Punkt, wie er ist */
export function orthoPoint(from: P, p: P): P {
  let h: unknown = null;
  try { h = rustNow<boolean>("edit_math_check", { job: { op: "ortho", from: { x: plain(from?.x), y: plain(from?.y) }, p: { x: plain(p?.x), y: plain(p?.y) } } }); } catch { h = null; }
  if (typeof h === "boolean") return h ? { x: p.x, y: from.y } : { x: from.x, y: p.y };
  noAnswer("orthoPoint");
  return { x: p.x, y: p.y };
}
