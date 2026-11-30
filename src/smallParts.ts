/**
 * KLEINE TEILE: Etikett, Schlüsselanhänger, Fotorahmen. Die Teile rechnet nur Rust (src-tauri/src/smallparts.rs); hier bleiben
 * Typen, Auswahllisten und das Verteilen aufs Bett. Alles in mm, Y nach oben, Mitte bei (0, 0).
 */
import type { MultiPolygon } from "polygon-clipping";
import type { XY } from "./nameConnect.ts";

export const close = (r: XY[]): XY[] => [...r, r[0]];

export interface PartBox { x0: number; y0: number; x1: number; y1: number }
export interface SmallPart { cut: MultiPolygon; textBox: PartBox | null; key: string }
export interface SmallResult { parts: SmallPart[]; warnings: string[] }

// ---------------- Etikett ----------------
export interface LabelOptions { width: number; height: number; radius: number; holeD: number; holes: 0 | 1 | 2 }

// ---------------- Schlüsselanhänger ----------------
export type KeyShape = "round" | "pill" | "rect";
export const KEY_SHAPES: KeyShape[] = ["pill", "round", "rect"];
export interface KeychainOptions { shape: KeyShape; width: number; height: number; holeD: number; ring: number }

// ---------------- Fotorahmen ----------------
export type FrameStyle = "plain" | "rounded" | "scallop";
export const FRAME_STYLES: FrameStyle[] = ["plain", "rounded", "scallop"];
export interface FrameOptions { photoW: number; photoH: number; border: number; overlap: number; clear: number; style: FrameStyle; hanger: boolean }

export interface Box { x0: number; y0: number; x1: number; y1: number }

/**
 * Teile aufs Bett legen: nebeneinander, mittig. Ist die Reihe breiter als das Bett, in weitere Reihen umbrechen
 * (erste Reihe oben). Rückgabe: linke untere Ecke je Teil in mm. Passt alles in eine Reihe, liegt jedes Teil
 * mittig in der Höhe – wie bisher.
 */
export function rowLayout(parts: Box[], bedW: number, bedH: number, gap = 5, margin = 5): { x: number; y: number }[] {
  const rows: { items: number[]; w: number; h: number }[] = [];
  parts.forEach((b, i) => {
    const w = b.x1 - b.x0, h = b.y1 - b.y0, row = rows[rows.length - 1];
    if (row && row.w + gap + w <= bedW - 2 * margin) { row.items.push(i); row.w += gap + w; row.h = Math.max(row.h, h); }
    else rows.push({ items: [i], w, h });
  });
  const total = rows.reduce((s, r) => s + r.h, 0) + gap * Math.max(0, rows.length - 1);
  let top = total <= bedH - 2 * margin ? (bedH + total) / 2 : margin + total;
  const out: { x: number; y: number }[] = [];
  for (const row of rows) {
    let x = Math.max(margin, (bedW - row.w) / 2);
    for (const i of row.items) {
      const b = parts[i], h = b.y1 - b.y0;
      out[i] = { x, y: top - row.h + (row.h - h) / 2 };
      x += b.x1 - b.x0 + gap;
    }
    top -= row.h + gap;
  }
  return out;
}
