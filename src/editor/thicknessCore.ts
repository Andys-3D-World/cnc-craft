/**
 * MATERIALSTÄRKE ANPASSEN – gerechnet nur in Rust (src-tauri/src/editops.rs: adjust_thickness, guess_thickness);
 * das Fenster ist thickness.ts.
 */
import type { Pt } from "../shapeTransform.ts";
import { rustNow } from "../wasm/rustNow.ts";

export interface ThickOptions {
  from: number;    // gezeichnete Stärke (mm)
  to: number;      // gemessene Stärke (mm)
  tol: number;     // ± mm, wie genau der Schlitz der alten Stärke entsprechen muss
  slots: boolean;
  tabs: boolean;
  holes: boolean;
  scale: number;   // ganzes Modell skalieren (%), 100 = nein
  kerf: number;    // Schnittspalt (mm)
}

export type MarkKind = "slot" | "tab" | "hole";
export interface ThickResult {
  shapes: any[];                          // geänderte Kopien (gleiche IDs wie die Originale)
  marks: { pts: Pt[]; kind: MarkKind }[]; // geänderte Stellen (für die Vorschau)
  slots: number; tabs: number; holes: number;
  tight: number;                          // erkannt, aber zu wenig Platz zum Verbreitern
}

type Got = { result: ThickResult; guess: number | null };
function thickNow(src: any[], o: ThickOptions): Got {
  const r = rustNow<Got>("thickness_check", { src, o, full: true });
  if (!r || !r.result || !Array.isArray(r.result.shapes)) throw new Error("thickness_check: Rust (WebAssembly) is not available");
  return r;
}

/** Schlitze, Zapfen und Löcher auf die gemessene Stärke bringen – rechnet nur Rust (editops.rs, sofort als WebAssembly) */
export const adjustThickness = (src: any[], o: ThickOptions): ThickResult => thickNow(src, o).result;

/** Häufigste Schlitzbreite in der Zeichnung (mm) als Vorschlag für die gezeichnete Stärke; null = keine gefunden */
export const guessThickness = (src: any[]): number | null =>
  thickNow(src, { from: 3, to: 3, tol: 0.2, slots: false, tabs: false, holes: false, scale: 100, kerf: 0 }).guess;
