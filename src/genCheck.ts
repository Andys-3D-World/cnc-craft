/**
 * PRÜFUNG VON GENERATOR-ERGEBNISSEN (ohne Oberfläche, alle Maße in mm) – gerechnet nur in Rust (src-tauri/src/genresult.rs)
 *
 * cleanPoints: Punkte, die fast aufeinander liegen, entfernen (machen nur winzige Fahrbefehle).
 * thinnestWeb: dünnster Steg zwischen zwei Schnittlinien; dort kann das Teil beim Schneiden oder danach brechen.
 * outsideBed:  ragt etwas über das Bett?
 */
import { rustNow } from "./wasm/rustNow.ts";

export interface GcPt { x: number; y: number }
export interface GcPath { pts: GcPt[]; closed: boolean }

/** gerechnet wird nur in Rust (genresult.rs, als WebAssembly); ohne Antwort ein Fehler */
function genNow<T>(call: unknown[]): T {
  const r = rustNow<unknown[]>("gen_result_check", { calls: [JSON.parse(JSON.stringify(call))] });
  if (!Array.isArray(r) || r.length !== 1) throw new Error(`generator check ${String(call[0])}: no answer from Rust (WebAssembly)`);
  return r[0] as T;
}

/** Punkte, die fast aufeinander liegen, entfernen – dieselben Punkt-Objekte, nur weniger */
export function cleanPoints<P extends GcPt>(pts: P[], closed: boolean, tol: number): P[] {
  if (pts.length < 2) return pts;
  const keep = genNow<number[]>(["cleanPoints", pts.map(p => ({ x: p.x, y: p.y })), closed, tol]);
  return keep.length === pts.length ? pts : keep.map(i => pts[i]);
}

/** Kleinster Abstand zwischen verschiedenen Pfaden, gesucht bis `limit` mm. null = nichts Näheres gefunden */
export function thinnestWeb(paths: GcPath[], limit: number): number | null {
  return genNow<number | null>(["thinnestWeb", paths, limit]);
}

/** Gesamtgröße, wenn sie nicht ins Bett (0…w, 0…h) passt, sonst null */
export function outsideBed(paths: GcPath[], w: number, h: number, tol = 0.01): { w: number; h: number } | null {
  return genNow<{ w: number; h: number } | null>(["outsideBed", paths, w, h, tol]);
}

/** Ab wann ein Steg als zu dünn gilt (mm): Richtwerte je Maschinenart */
export function minWebFor(mode: string): number {
  return genNow<number>(["minWebFor", mode]);
}
