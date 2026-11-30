/**
 * EINE ECKE VERRUNDEN/FASEN UND LINIEN VERLÄNGERN – gerechnet nur in Rust (src-tauri/src/snapgeom.rs, sofort als
 * WebAssembly). Maus-Teil: cornerTool.ts
 *
 * Ecke: nur die angeklickte Ecke einer Polylinie bekommt einen Bogen mit Radius r (bzw. eine Fase mit Schenkellänge r).
 *   Anders als „Verrunden“ für die ganze Form wird nichts heimlich verkleinert: passt der Radius nicht an die Kanten,
 *   gibt es eine Meldung.
 * Verlängern: das angeklickte Ende einer offenen Linie läuft geradeaus weiter bis zur nächsten Form (Gegenstück zu Stutzen).
 */
import { primXY, type Prim } from "./snapGeom.ts";
import { rustNow } from "../wasm/rustNow.ts";

export interface P { x: number; y: number }

function snapNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("snap_parts", args);
  if (r === null) throw new Error(`snap_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}
const xy = (pts: P[]) => pts.map(q => ({ x: q.x, y: q.y }));

/** Nächste Ecke einer Polylinie zur Maus (innerhalb tol), -1 = keine. Offene Linien: Anfang und Ende sind keine Ecken */
export const nearestCorner = (pts: P[], closed: boolean, at: P, tol: number): number =>
  snapNow({ op: "nearestCorner", pts: xy(pts), closed, at: { x: at.x, y: at.y }, tol });

export type CornerError = "straight" | "tooBig" | "none";
export interface CornerResult { pts: P[]; error?: CornerError; arc?: P[] }

/**
 * Ecke i verrunden (chamfer = false) oder fasen. r in denselben Einheiten wie die Punkte.
 * pts: neue Punktliste; arc: nur das neue Stück (für die Vorschau). tol: größte Abweichung des Bogens als Vieleck
 */
export const filletCorner = (pts: P[], closed: boolean, i: number, r: number, chamfer: boolean, tol = 0.02): CornerResult =>
  snapNow({ op: "fillet", pts: xy(pts), closed, i, r, chamfer, tol });

/**
 * Ende einer offenen Linie bis zur nächsten Form verlängern.
 * end = "start" oder "end"; targets: Bausteine der anderen Formen (snapGeom.ts), maxLen: wie weit höchstens gesucht wird.
 * Ergebnis: der neue Endpunkt, null = nichts in Reichweite
 */
export const extendTo = (pts: P[], end: "start" | "end", targets: Prim[], maxLen: number): P | null =>
  snapNow<{ to: P | null }>({ op: "extend", pts: xy(pts), end, targets: targets.map(primXY), maxLen }).to;
