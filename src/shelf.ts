/**
 * STECKREGAL: Regal aus Platten, das ohne Leim und Schrauben zusammengesteckt wird (Fenster: editor/shelfGen.ts)
 *
 * Die Teile und ihr Anordnen aufs Bett rechnet nur noch Rust (src-tauri/src/slotparts.rs – in der App und als WebAssembly).
 * Hier bleiben Einstellungen und Typen.
 *
 * Zwei Seitenwände (Tiefe × Höhe) und mehrere Böden (Breite × Tiefe). Kreuzschlitze, je halb so tief wie das Regal:
 *   Seitenwand: Schlitze von hinten bis zur Mitte, je Boden einer
 *   Boden:      Schlitze von vorne bis zur Mitte, an beiden Enden (um den Überstand nach innen versetzt)
 * Schlitzbreite = Materialdicke + Spiel. An der Fräse bekommen die Schlitz-Gründe Dogbones (sonst bleibt der
 * Fräser-Radius stehen und die Platten rutschen nicht ganz hinein). Auf Wunsch ein Bogen unten in den Seitenwänden,
 * dann steht das Regal auf zwei Füßen.
 *
 * Nur Geometrie (Tests: `npm test`). Alles in mm, Y nach oben. Seitenwand: x = Tiefe (0 vorne), y = Höhe.
 * Boden: x = Breite, y = Tiefe (0 vorne).
 */
import type { MultiPolygon } from "polygon-clipping";
import type { Relief, XY } from "./joints.ts";
import { rustNow } from "./wasm/rustNow.ts";

export interface ShelfOptions {
  width: number;       // Breite der Böden (mm)
  height: number;      // Höhe der Seitenwände (mm)
  depth: number;       // Tiefe (mm)
  shelves: number;     // Anzahl Böden (2 … 10)
  thickness: number;   // Materialdicke (mm)
  bottom: number;      // Höhe des untersten Bodens (Schlitz-Mitte über dem Boden, mm)
  top: number;         // Abstand oberster Boden bis Oberkante (Schlitz-Mitte, mm)
  overhang: number;    // so weit stehen die Böden seitlich über (mm)
  clearance: number;   // Spiel im Schlitz (mm)
  tool: number;        // Fräser-Ø (0 = Laser)
  relief: Relief;      // Dogbones an den Schlitz-Gründen
  feet: boolean;       // Bogen unten in den Seitenwänden
}

export interface ShelfPart { kind: "side" | "shelf"; area: MultiPolygon; w: number; h: number }
export interface ShelfResult { parts: ShelfPart[]; levels: number[]; slotX: number[]; slotW: number; spacing: number; warnings: string[] }


let warned = false;
/**
 * Teile in Reihen auf eine Fläche legen (links nach rechts, dann nächste Reihe) – gibt die linke untere Ecke je Teil.
 * Rechnet nur Rust (layout_parts in slotparts.rs); ohne brauchbare Antwort null – dann wird nichts aufs Bett gelegt.
 */
export function layoutParts(sizes: { w: number; h: number }[], maxW: number, gap = 6): { at: XY[]; w: number; h: number } | null {
  const r = rustNow<{ at: XY[]; w: number; h: number }>("genhelp_parts", { op: "layoutParts", sizes: sizes.map(s => ({ w: s.w, h: s.h })), maxW, gap });
  if (r && Array.isArray(r.at) && r.at.length === sizes.length) return r;
  if (!warned) { warned = true; console.warn("layoutParts: no usable answer from Rust (WebAssembly)"); }
  return null;
}
