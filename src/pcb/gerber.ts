/**
 * GERBER LESEN (RS-274X, Grundlage: Ucamco „Gerber Layer Format Specification“) – reine Rechnung, Tests in tests/pcb.test.ts
 *
 * Ergebnis: eine Liste von Flächen in mm, in Zeichen-Reihenfolge, jede „dunkel“ (Kupfer) oder „hell“ (löscht):
 *   stroke  Strich mit rundem Pinsel   poly  Vieleck (Region, gezogenes Rechteck)
 *   flash   Blitz einer Blende aus Teilen (an/aus – Makros und Blenden mit Loch)
 * lines = Mittellinien aller Striche (für die Platinenkontur).
 * Was nicht verstanden wird, kommt als Hinweis zurück – nie still weglassen.
 */
import { readNow } from "../importers/importRust.ts";
import { pcbNow } from "./pcbRust.ts";

export type Pt2 = [number, number];
export type FlashPart = { on: boolean; c: [number, number, number] } | { on: boolean; p: Pt2[] };
export type GObj =
  | { k: "stroke"; dark: boolean; a: Pt2; b: Pt2; r: number }
  | { k: "poly"; dark: boolean; p: Pt2[] }
  | { k: "flash"; dark: boolean; parts: FlashPart[] };

export interface GerberFile {
  objs: GObj[];
  lines: Pt2[][];            // zusammenhängende Mittellinien (Bögen aufgelöst)
  func: string;              // %TF.FileFunction (z. B. "Copper,L1,Top"), sonst ""
  warnings: string[];        // Kennungen: "aperture", "macro", "block", "syntax", "units", "negative"
}


/** Sieht der Text wie Gerber aus? */
export const looksLikeGerber = (t: string) => /%FS[LTD]?[AI]X\d\d/.test(t.slice(0, 20000)) || /%MO(MM|IN)\*%/.test(t.slice(0, 20000)) || (/%ADD\d+/.test(t.slice(0, 20000)) && /D0?[123]\*/.test(t));

/** Gerber lesen – nur in Rust (src-tauri/src/pcbparse.rs, sofort als WebAssembly) */
export const parseGerber = (text: string): GerberFile => readNow("pcb_parse_now", { kind: "gerber", text });


export interface Box { x0: number; y0: number; x1: number; y1: number }
/** Umriss aller dunklen Teile – nur Rust (pcbjob.rs). null = nichts (oder keine Antwort) */
export function gerberBox(objs: GObj[]): Box | null {
  return pcbNow<Box>(["gerberBox", objs]);
}
