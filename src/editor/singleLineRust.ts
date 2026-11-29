/**
 * EINZELLINIEN-SCHRIFT GEGEN RUST PRÜFEN (src-tauri/src/singleline.rs)
 *
 * Rust hat dieselbe SVG-Schrift fest eingebaut und wandelt den Text ein zweites Mal in Linien um; das Fenster vergleicht.
 * Gezeichnet wird weiter das Ergebnis des Fensters. Höchstens ein Vergleich alle 2 Sekunden (das Material-Testraster
 * beschriftet viele Felder hintereinander), Texte bis 2000 Zeichen.
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import type { TextParams, TracedText } from "./textTool";

let last = 0;

/** Einstellungen, die Rust braucht (wie `singleline::TextParams`) */
export const singleLineParams = (p: TextParams) =>
  ({ text: p.text, heightMm: p.heightMm, italic: !!p.italic, align: p.align, lineSpacing: p.lineSpacing, letterSpacing: p.letterSpacing });

/** Ergebnis zum Vergleichen: die Linien so, wie sie als JSON aussehen */
export const singleLineSummary = (t: TracedText) => JSON.parse(JSON.stringify(t));

export function checkSingleLine(p: TextParams, t: TracedText) {
  if (!importInApp() || typeof p.text !== "string" || p.text.length > 2000) return;
  const now = Date.now();
  if (now - last < 2000) return;
  last = now;
  checkImport("single_line_check", { p: singleLineParams(p) }, singleLineSummary(t));
}
