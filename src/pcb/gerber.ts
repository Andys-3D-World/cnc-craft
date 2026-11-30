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
export function gerberBox(objs: GObj[]): Box | null {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  const add = (x: number, y: number, r = 0) => { x0 = Math.min(x0, x - r); y0 = Math.min(y0, y - r); x1 = Math.max(x1, x + r); y1 = Math.max(y1, y + r); };
  for (const o of objs) {
    if (!o.dark) continue;
    if (o.k === "stroke") { add(o.a[0], o.a[1], o.r); add(o.b[0], o.b[1], o.r); }
    else if (o.k === "poly") for (const p of o.p) add(p[0], p[1]);
    else for (const s of o.parts) if (s.on) { if ("c" in s) add(s.c[0], s.c[1], s.c[2]); else for (const p of s.p) add(p[0], p[1]); }
  }
  return x1 >= x0 ? { x0, y0, x1, y1 } : null;
}
