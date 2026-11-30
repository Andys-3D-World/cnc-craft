/**
 * VERSATZ FÜR OFFENE LINIEN – gerechnet nur in Rust (src-tauri/src/offsetopen.rs, sofort als WebAssembly).
 * Dialog und Seite anklicken: commands.ts
 *
 * Jedes gerade Stück wird um d zur Seite geschoben (d > 0 = links in Zeichenrichtung, d < 0 = rechts).
 *   1. Grob versetzen: innen treffen sich die Stücke an ihrem Schnittpunkt, außen spitz – bei sehr spitzen Ecken
 *      (mehr als 120° Richtungswechsel) ein Bogen um die alte Ecke, damit nichts weit hinaussticht.
 *   2. Wo sich das Ergebnis selbst kreuzt (enge Kurven, schmale Buchten), wird es aufgeschnitten. Jedes Stück, das
 *      näher als d an der Originallinie liegt, fällt weg – so bleiben keine Schleifen.
 * Ergebnis: eine oder mehrere Linien (mehrere, wenn eine Bucht den Versatz unterbricht), oder keine.
 * Die Enden der Linie bleiben gerade (senkrecht verschoben).
 */
import { rustNow } from "../wasm/rustNow.ts";

export interface P { x: number; y: number }

const xy = (pts: P[]) => pts.map(q => ({ x: q.x, y: q.y }));
function offsetNow(pts: P[], d: number, tol: number, at: P | null): { lines: P[][]; side: number | null } {
  const r = rustNow<{ lines: P[][]; side: number | null }>("offset_open", { pts: xy(pts), d, tol, at: at ? { x: at.x, y: at.y } : null });
  if (!r || !Array.isArray(r.lines)) throw new Error("offset_open: Rust (WebAssembly) is not available");
  return r;
}

/**
 * Parallele zu einer offenen Linie. d > 0 = links, d < 0 = rechts (in Zeichenrichtung). tol: größte Abweichung der Bögen.
 * Ergebnis: Linien (Punktlisten); leer, wenn nichts übrig bleibt
 */
export const offsetOpenPath = (pts: P[], d: number, tol = 0.02): P[][] => offsetNow(pts, d, tol, null).lines;

/** Auf welcher Seite der Linie liegt der Punkt? +1 = links, -1 = rechts (am nächsten Stück gemessen) */
export const sideOf = (pts: P[], at: P): number => offsetNow(pts, 0, 0.02, at).side ?? 1;
