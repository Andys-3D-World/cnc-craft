/**
 * EINZELLINIEN-SCHRIFT GEGEN RUST PRÜFEN (src-tauri/src/singleline.rs)
 *
 * Rust hat dieselbe SVG-Schrift fest eingebaut und wandelt den Text ein zweites Mal in Linien um; das Fenster vergleicht.
 * Gezeichnet wird weiter das Ergebnis des Fensters. Höchstens ein Vergleich alle 2 Sekunden (das Material-Testraster
 * beschriftet viele Felder hintereinander), Texte bis 2000 Zeichen.
 */
import type { TextParams, TracedText } from "./textTool";

/** Einstellungen, die Rust braucht (wie `singleline::TextParams`) */
export const singleLineParams = (p: TextParams) =>
  ({ text: p.text, heightMm: p.heightMm, italic: !!p.italic, align: p.align, lineSpacing: p.lineSpacing, letterSpacing: p.letterSpacing, ...(p.widthMm ? { widthMm: p.widthMm } : {}) });

/** Ergebnis zum Vergleichen: die Linien so, wie sie als JSON aussehen */
export const singleLineSummary = (t: TracedText) => JSON.parse(JSON.stringify(t));
