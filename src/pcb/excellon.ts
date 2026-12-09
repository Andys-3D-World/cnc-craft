/**
 * BOHRDATEIEN LESEN (Excellon / XNC) – reine Rechnung, Tests in tests/pcb.test.ts
 *
 * Ergebnis in mm: Löcher (Mitte, Ø) und Langlöcher (Mittellinie, Breite). Dateien ohne Dezimalpunkt brauchen das richtige
 * Zahlenformat; steht es nicht in der Datei, gilt das übliche (mm 3.3, Zoll 2.4) und guessed ist true.
 */
import { readNow } from "../importers/importRust.ts";
import { pcbNow } from "./pcbRust.ts";
export interface Hole { x: number; y: number; d: number }
export interface Slot { pts: [number, number][]; d: number }
export interface DrillFile { holes: Hole[]; slots: Slot[]; plated: "" | "plated" | "nonplated"; guessed: boolean; warnings: string[] }

/** Sieht der Text wie eine Bohrdatei aus? Erkennt nur Rust (pcbparse.rs); ohne Antwort nein */
export const looksLikeExcellon = (t: string): boolean => pcbNow<boolean>(["looksLikeExcellon", String(t ?? "")]) === true;

/** Für mehrdeutige Endungen (.nc, .tap): G-Code kennt M48 auch – hier muss ein Bohr-Kopf mit Einheit oder Werkzeug-Ø stehen
 *  (in den ersten 4000 Zeichen). Erkennt nur Rust (pcbparse.rs); ohne Antwort nein */
export const surelyExcellon = (t: string): boolean => pcbNow<boolean>(["surelyExcellon", String(t ?? "")]) === true;

/** Excellon lesen – nur in Rust (src-tauri/src/pcbparse.rs, sofort als WebAssembly) */
export const parseExcellon = (text: string): DrillFile => readNow("pcb_parse_now", { kind: "drill", text });

/** Löcher nach Durchmesser zusammenfassen (auf 0,01 mm) – nur Rust (pcbjob.rs); ohne Antwort: keine Liste */
export function bySize(holes: Hole[]): { d: number; holes: Hole[] }[] {
  return pcbNow<{ d: number; holes: Hole[] }[]>(["bySize", holes]) ?? [];
}
