/**
 * BELASTUNG DES FRÄSERS (ohne Oberfläche): Zahnvorschub, Spanvolumen und – nur bei Metall – die Leistung am Fräser.
 *
 * Gerechnet wird der schwerste übliche Fall: volle Nut (Fräser schneidet auf ganzer Breite), so wie beim Ausschneiden.
 *   Spanvolumen Q = ap × ae × vf     Leistung Pc = Q × kc     kc = kc1 × hm^−mc     hm = fz × 2/π (Mittel in der Nut)
 * kc1 (spezifische Schnittkraft bei 1 mm Spandicke) steht als BEREICH da, weil Legierung und Schneide viel ausmachen:
 * Stahl und rostfrei nach Sandvik Coromant (ISO P 1400–3100, ISO M 1800–2850 N/mm²); Alu, Messing und Kupfer sind
 * übliche Tabellenwerte. mc = 0,25 (üblich 0,2–0,3). Für Holz, Kunststoff, Schaum und Platinen gibt es keine
 * verlässlichen Werte: dort keine Leistung, lieber keine Zahl als eine erfundene.
 * Die Spindel gibt ihre Leistung erst bei voller Drehzahl ab (gleiches Drehmoment): darunter zählt der Anteil.
 * Gerechnet wird nur in Rust (src-tauri/src/calcops.rs); hier bleiben die Typen.
 */
import type { ToolType } from "./toolGraphics.ts";
import { loadNow } from "./calcOpsRust.ts";

/** Arten, für die die Rechnung stimmt: Schneide am Umfang, volle Nut möglich */

export interface LoadTool { type: ToolType; diameter: number; flutes: number; fluteLen: number; rpm: number; feedrate: number; stepZ: number }
export type LoadWarn = "rub" | "fast" | "deep" | "flute" | "power";
export interface CutLoad {
  fz: number;                       // mm je Zahn
  q: number;                        // Spanvolumen cm³/min
  watt: [number, number] | null;    // Leistung am Fräser von–bis (nur Metall)
  avail: number;                    // Leistung der Spindel bei dieser Drehzahl (0 = unbekannt)
  warn: LoadWarn[];
}

/** Belastung beim Vollnut-Fräsen; null = kein Fräser mit Schneiden (Bohrer, V-Stichel …) oder ohne Drehzahl. Rechnet nur Rust */
export const cutLoad = (tl: LoadTool, material: string, rec: { fz: number; stepZ: number }, spindleW = 0, maxRpm = 0): CutLoad | null =>
  loadNow(tl, material, rec, spindleW, maxRpm);
