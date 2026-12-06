/**
 * WERKZEUGWECHSEL-KOMMENTAR ERKENNEN (für toolChange.ts, ohne Maschine und Sprachdateien – damit es auch in Tests läuft)
 *
 * „WERKZEUGWECHSEL {i}: {name}, Durchmesser {d} mm …“ in irgendeiner eingebauten Sprache → Name und Ø; null = kein
 * Werkzeugwechsel (dann ist ein M0 eine gewöhnliche Pause). Gerechnet wird in Rust (src-wasm/toolnote.rs, Befehl
 * tool_note). Antwortet Rust nicht, gilt der Kommentar als gewöhnliche Pause (die Maschine steht dann bei M0).
 * tests/toolNoteRust.test.ts vergleicht mit festen Antworten der früheren Rechnung.
 */
import { rustNow } from "./wasm/rustNow.ts";

export type ToolNote = { name: string; d: number | null } | null;

/** tpls: die Muster in ASCII (ascii() aus i18n.ts), in der Reihenfolge, in der sie probiert werden */
export function parseToolNoteWith(note: string, tpls: string[]): ToolNote {
  try {
    const r = rustNow<{ r: ToolNote }>("tool_note", { note, tpls });
    if (r && "r" in r) return r.r;
  } catch { /* unten */ }
  console.warn("tool_note: keine Antwort von Rust – M0 gilt als gewöhnliche Pause");
  return null;
}
