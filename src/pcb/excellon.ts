/**
 * BOHRDATEIEN LESEN (Excellon / XNC) – reine Rechnung, Tests in tests/pcb.test.ts
 *
 * Ergebnis in mm: Löcher (Mitte, Ø) und Langlöcher (Mittellinie, Breite). Dateien ohne Dezimalpunkt brauchen das richtige
 * Zahlenformat; steht es nicht in der Datei, gilt das übliche (mm 3.3, Zoll 2.4) und guessed ist true.
 */
import { readNow } from "../importers/importRust.ts";
export interface Hole { x: number; y: number; d: number }
export interface Slot { pts: [number, number][]; d: number }
export interface DrillFile { holes: Hole[]; slots: Slot[]; plated: "" | "plated" | "nonplated"; guessed: boolean; warnings: string[] }

export const looksLikeExcellon = (t: string) => /(^|\n)\s*M48\b/.test(t.slice(0, 20000)) || (/(^|\n)T\d+C[\d.]/.test(t.slice(0, 20000)) && /(^|\n)X[-+\d.]/.test(t));

/** Für mehrdeutige Endungen (.nc, .tap): G-Code kennt M48 auch – hier muss ein Bohr-Kopf mit Einheit oder Werkzeug-Ø stehen */
export const surelyExcellon = (t: string) => { const h = t.slice(0, 4000); return /(^|\n)\s*M48\b/.test(h) && /(^|\n)\s*(METRIC|INCH|M71|M72|T\d+(F\d+)?(S\d+)?C[\d.]+)/.test(h) && !/(^|\n)\s*G2[01]\b/.test(h); };

/** Excellon lesen – nur in Rust (src-tauri/src/pcbparse.rs, sofort als WebAssembly) */
export const parseExcellon = (text: string): DrillFile => readNow("pcb_parse_now", { kind: "drill", text });

/** Löcher nach Durchmesser zusammenfassen (auf 0,01 mm) */
export function bySize(holes: Hole[]): { d: number; holes: Hole[] }[] {
  const m = new Map<number, Hole[]>();
  for (const h of holes) { const k = Math.round(h.d * 100) / 100; const l = m.get(k); if (l) l.push(h); else m.set(k, [h]); }
  return [...m.entries()].sort((a, b) => a[0] - b[0]).map(([d, hs]) => ({ d, holes: hs }));
}
