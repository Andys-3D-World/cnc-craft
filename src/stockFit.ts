/**
 * PASST DER AUFTRAG INS ROHTEIL? (reine Rechnung, Tests in tests/stockFit.test.ts)
 * Nur Warnungen – am G-Code ändert sich nichts.
 */
import { inputsOnly } from "./editor/inputsOnly.ts";
export interface Box { x0: number; y0: number; x1: number; y1: number }
export interface StockRect { x: number; y: number; w: number; h: number }

/** Wie viele Umrisse ragen über das Rohteil hinaus */
export const countOutside = (boxes: Box[], s: StockRect): number =>
  inputsOnly<{ outside: number }>({ op: "stockFit", boxes: boxes.map(b => ({ ...b })), stock: { x: s.x, y: s.y, w: s.w, h: s.h }, gcode: "" }).outside;

/**
 * Tiefste Z-Stelle eines Fräsprogramms (0 = nie unter der Oberseite). Zählt nicht: Antasten (G38), Maschinen-
 * Koordinaten (G53), Nullpunkt-Befehle (G10, G92) und relative Wege (G91).
 */
export const deepestZ = (gcode: string): number =>
  inputsOnly<{ deepest: number | null }>({ op: "stockFit", boxes: [], stock: { x: 0, y: 0, w: 0, h: 0 }, gcode }).deepest ?? 0;
