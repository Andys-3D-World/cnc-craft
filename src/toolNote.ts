/**
 * WERKZEUGWECHSEL-KOMMENTAR ERKENNEN (für toolChange.ts, ohne Maschine und Sprachdateien – damit es auch in Tests läuft)
 *
 * „WERKZEUGWECHSEL {i}: {name}, Durchmesser {d} mm …“ in irgendeiner eingebauten Sprache → Name und Ø; null = kein
 * Werkzeugwechsel (dann ist ein M0 eine gewöhnliche Pause). Gerechnet wird in Rust (src-wasm/toolnote.rs, Befehl
 * tool_note); parseToolNoteTs ist die bisherige Rechnung und springt ein, solange die WebAssembly-Datei fehlt.
 * tests/toolNoteRust.test.ts vergleicht beide.
 */
import { rustNow } from "./wasm/rustNow.ts";

export type ToolNote = { name: string; d: number | null } | null;

/** tpls: die Muster in ASCII (ascii() aus i18n.ts), in der Reihenfolge, in der sie probiert werden */
export function parseToolNoteWith(note: string, tpls: string[]): ToolNote {
  const r = rustNow<{ r: ToolNote }>("tool_note", { note, tpls });
  return r && "r" in r ? r.r : parseToolNoteTs(note, tpls);
}

export function parseToolNoteTs(note: string, tpls: string[]): ToolNote {
  for (const tpl of tpls) {
    const parts = tpl.split(/(\{i\}|\{name\}|\{d\})/);
    const keys: string[] = [];
    const re = parts.map(p => {
      if (p === "{i}") { keys.push("i"); return "(\\d+)"; }
      if (p === "{d}") { keys.push("d"); return "([\\d.]+)"; }
      if (p === "{name}") { keys.push("name"); return "(.+?)"; }
      return p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    }).join("");
    const m = note.match(new RegExp("^" + re + "$", "i"));
    if (m) {
      const g = (k: string) => m[keys.indexOf(k) + 1];
      const d = parseFloat(g("d"));
      return { name: g("name") || "", d: Number.isFinite(d) ? d : null };
    }
  }
  return null;
}
