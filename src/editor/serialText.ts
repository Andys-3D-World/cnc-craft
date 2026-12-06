/**
 * SERIENNUMMERN: CSV lesen und Platzhalter füllen (für serial.ts, ohne Fenster – damit es auch in Tests läuft)
 *
 * Gerechnet nur in Rust (src-wasm/serialtext.rs, Befehl serial_text); ohne Antwort gibt es einen Fehler.
 * tests/serialTextRust.test.ts vergleicht mit festen Antworten der früheren Rechnung.
 *   {n}            fortlaufende Nummer (Start, Schritt, Stellen mit führenden Nullen)
 *   {Spaltenname}  Wert aus einer CSV-Datei (erste Zeile = Spaltennamen), {1}, {2} … = Spalte 1, 2 …
 */
import { rustOnly } from "../wasm/rustNow.ts";

export interface Csv { header: string[]; rows: string[][] }
export interface SerialNumbering { start: number; step: number; digits: number }

/** CSV lesen: Trennzeichen ; , oder Tab (automatisch), Anführungszeichen wie in Excel/LibreOffice */
export function parseCsv(text: string): Csv {
  return rustOnly<Csv>("serial_text", { op: "csv", text }, "serial csv", r => r, r => !!r && Array.isArray(r.header) && Array.isArray(r.rows));
}

/** Platzhalter ersetzen; unbekannte bleiben stehen */
export function fillIn(text: string, vars: Record<string, string>): string {
  return rustOnly<string>("serial_text", { op: "fill", text, vars }, "serial fill", r => r.s, x => typeof x === "string");
}

/** Werte der Kopie Nummer i */
export function varsFor(i: number, o: SerialNumbering, csv: Csv | null): Record<string, string> {
  return rustOnly<Record<string, string>>("serial_text", {
    op: "vars", i, start: o.start, step: o.step, digits: o.digits, header: csv?.header ?? [], row: csv?.rows[i] ?? null
  }, "serial vars", r => r, r => !!r && typeof r.n === "string");
}

/** alle Platzhalter-Namen in den Texten der Vorlage (jeder einmal) */
export function placeholderNames(texts: string[]): string[] {
  return rustOnly<string[]>("serial_text", { op: "names", texts }, "serial names", r => r, Array.isArray);
}
