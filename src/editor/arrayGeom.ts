/**
 * ARRAY: Raster- und Kreis-Anordnung – gerechnet nur in Rust (src-tauri/src/layoutops.rs, sofort als WebAssembly).
 * Einheiten sind egal, solange alle Werte dieselbe haben. Das Original zählt immer mit und liegt an Stelle (0, 0)
 * bzw. beim Winkel 0: geliefert werden nur die Kopien.
 */
import { rustNow } from "../wasm/rustNow.ts";

export interface Offset { col: number; row: number; dx: number; dy: number }
export interface PolarPlacement { index: number; angle: number; dx: number; dy: number }

/** Abstand von Kopie zu Kopie: "gap" = freier Raum zwischen den Teilen, "pitch" = Mitte zu Mitte */
export function gridStep(mode: "gap" | "pitch", size: number, value: number): number {
  return mode === "gap" ? size + value : value;
}

function layoutNow<T>(job: Record<string, unknown>): T {
  const r = rustNow<T>("layout_check", { job });
  if (r === null) throw new Error("layout_check: Rust (WebAssembly) is not available");
  return r;
}

/** Alle Kopien eines Rasters: nach rechts und oben, negative Schritte gehen nach links und unten (rechnet Rust) */
export const gridOffsets = (cols: number, rows: number, stepX: number, stepY: number): Offset[] =>
  layoutNow({ op: "grid", spacing: "pitch", sizeX: 0, sizeY: 0, gapX: stepX, gapY: stepY, cols, rows });

/**
 * Alle Kopien um einen Mittelpunkt. count zählt das Original mit. dx/dy = Verschiebung des Bezugspunkts `from`
 * (gebraucht, wenn die Kopien sich nicht mitdrehen). Positiver Winkel = gegen den Uhrzeigersinn. Rechnet Rust.
 */
export const polarPlacements = (count: number, cx: number, cy: number, from: { x: number; y: number }, totalRad: number): PolarPlacement[] =>
  layoutNow({ op: "polar", count, cx, cy, from: { x: from.x, y: from.y }, totalRad });
