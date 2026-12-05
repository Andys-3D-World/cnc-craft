/**
 * SERIENNUMMERN: CSV lesen und Platzhalter füllen (für serial.ts, ohne Fenster – damit es auch in Tests läuft)
 *
 * Gerechnet wird in Rust (src-wasm/serialtext.rs, Befehl serial_text); die *Ts-Fassungen sind die bisherige Rechnung
 * und springen ein, solange die WebAssembly-Datei fehlt. tests/serialTextRust.test.ts vergleicht beide.
 *   {n}            fortlaufende Nummer (Start, Schritt, Stellen mit führenden Nullen)
 *   {Spaltenname}  Wert aus einer CSV-Datei (erste Zeile = Spaltennamen), {1}, {2} … = Spalte 1, 2 …
 */
import { rustNow } from "../wasm/rustNow.ts";

export interface Csv { header: string[]; rows: string[][] }
export interface SerialNumbering { start: number; step: number; digits: number }

const PLACEHOLDER = /\{([^{}\n]{1,40})\}/g;
const own = (o: object, k: string) => Object.prototype.hasOwnProperty.call(o, k);

/** CSV lesen: Trennzeichen ; , oder Tab (automatisch), Anführungszeichen wie in Excel/LibreOffice */
export function parseCsv(text: string): Csv {
  const r = rustNow<Csv>("serial_text", { op: "csv", text });
  return r && Array.isArray(r.header) && Array.isArray(r.rows) ? r : parseCsvTs(text);
}

export function parseCsvTs(text: string): Csv {
  text = text.replace(/^﻿/, "");
  const first = text.split(/\r?\n/)[0] || "";
  const count = (c: string) => first.split(c).length;
  const sep = [";", ",", "\t"].sort((a, b) => count(b) - count(a))[0];
  const rows: string[][] = [];
  let row: string[] = [], cell = "", quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') { cell += '"'; i++; }
      else if (c === '"') quoted = false;
      else cell += c;
    } else if (c === '"' && cell === "") quoted = true;
    else if (c === sep) { row.push(cell); cell = ""; }
    else if (c === "\n" || c === "\r") {
      if (c === "\r" && text[i + 1] === "\n") i++;
      row.push(cell); cell = "";
      if (row.some(x => x.trim())) rows.push(row);
      row = [];
    } else cell += c;
  }
  row.push(cell);
  if (row.some(x => x.trim())) rows.push(row);
  const header = (rows.shift() || []).map(h => h.trim());
  return { header, rows };
}

/** Platzhalter ersetzen; unbekannte bleiben stehen */
export function fillIn(text: string, vars: Record<string, string>): string {
  const r = rustNow<{ s: string }>("serial_text", { op: "fill", text, vars });
  return typeof r?.s === "string" ? r.s : fillInTs(text, vars);
}

export function fillInTs(text: string, vars: Record<string, string>): string {
  return text.replace(PLACEHOLDER, (m, k) => {
    const key = String(k).trim();
    // nur eigene Namen (sonst wäre z. B. {constructor} eine Funktion von Object)
    if (own(vars, key)) return vars[key];
    const low = key.toLowerCase();
    const hit = Object.keys(vars).find(v => v.toLowerCase() === low);
    return hit !== undefined ? vars[hit] : m;
  });
}

/** Werte der Kopie Nummer i */
export function varsFor(i: number, o: SerialNumbering, csv: Csv | null): Record<string, string> {
  const r = rustNow<Record<string, string>>("serial_text", {
    op: "vars", i, start: o.start, step: o.step, digits: o.digits, header: csv?.header ?? [], row: csv?.rows[i] ?? null
  });
  return r && typeof r.n === "string" ? r : varsForTs(i, o, csv);
}

export function varsForTs(i: number, o: SerialNumbering, csv: Csv | null): Record<string, string> {
  const num = o.start + i * o.step;
  const v: Record<string, string> = { n: (num < 0 ? "-" : "") + String(Math.abs(num)).padStart(o.digits, "0") };
  if (csv) {
    const r = csv.rows[i] || [];
    csv.header.forEach((h, j) => { if (h) v[h] = (r[j] ?? "").trim(); });
    r.forEach((x, j) => { v[String(j + 1)] = x.trim(); });
  }
  return v;
}

/** alle Platzhalter-Namen in den Texten der Vorlage (jeder einmal) */
export function placeholderNames(texts: string[]): string[] {
  const r = rustNow<string[]>("serial_text", { op: "names", texts });
  return Array.isArray(r) ? r : placeholderNamesTs(texts);
}

export function placeholderNamesTs(texts: string[]): string[] {
  const set = new Set<string>();
  for (const txt of texts) for (const m of txt.matchAll(PLACEHOLDER)) set.add(m[1].trim());
  return [...set];
}
