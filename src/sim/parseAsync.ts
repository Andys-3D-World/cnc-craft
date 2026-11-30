/**
 * G-CODE EINLESEN (Simulation): gelesen wird nur in Rust (gcodesim.rs). In der App gehen große Programme über die
 * Brücke (parseRust.ts) – das Fenster bleibt dabei bedienbar. Sonst (Vorschau im Browser) und wenn das nicht geht,
 * liest dieselbe Rust-Datei sofort als WebAssembly (parseGcodeProgram) – gleiches Ergebnis.
 */
import { parseGcodeProgram, type ParseOptions, type SimProgram } from "./gcodeParser";
import { parseInRust, rustParseOn } from "./parseRust";

/** Ab so vielen Zeilen lohnt der Weg über die Brücke (Mac: etwa 0,05 s Lesezeit, auf alten Rechnern deutlich mehr) */
export const WORKER_MIN_LINES = 100_000;

/** Liest `lines`. Das Ergebnis enthält dieselben Zeilen (`lines`) wie übergeben. */
export function parseGcodeAsync(lines: string[], opts: ParseOptions = {}): Promise<SimProgram> {
  if (rustParseOn(opts)) return parseInRust(lines, opts).catch(() => parseGcodeProgram(lines, opts));
  return Promise.resolve().then(() => parseGcodeProgram(lines, opts));
}
