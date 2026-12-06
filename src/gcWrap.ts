/**
 * EIN GANZES FRÄSPROGRAMM UM FERTIGE BAHNEN (Foto-V-Carve, Leisten; Planfräsen rechnet das in facing.rs selbst):
 * Überschrift, Werkzeug, G21/G90/G17, sichere Höhe, Spindel an und warten, Bahnen, Spindel aus, Parken, Ende.
 * Gerechnet nur in Rust (src-wasm/facing.rs, wrap / Befehl gc_wrap); ohne Antwort gibt es einen Fehler und kein Programm
 * (tests/gcWrapRust.test.ts, feste Antworten der früheren Rechnung).
 */
import { rustOnly } from "./wasm/rustNow.ts";

/** Schlüssel der Kommentare, die das Programm braucht (dazu der Schlüssel der Überschrift) */
export const WRAP_TEXTS = ["gc.tool", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.spindleOn", "gc.spinUp", "gc.spindleOff", "gc.park", "gc.end"];

export interface WrapJob {
  /** Schlüssel → übersetzter Text in ASCII, Platzhalter noch offen */
  texts: Record<string, string>;
  /** Überschrift: Schlüssel und Werte, in dieser Reihenfolge eingesetzt */
  head: { key: string; vals: [string, string | number][] };
  /** Werkzeugname in ASCII */
  name: string;
  d: number;
  rpm: number;
  /** M3 oder M4 */
  spindle: string;
  lines: string[];
}

/** das ganze Programm als Text; wirft, wenn Rust nicht antwortet */
export function wrapProgram(j: WrapJob): string {
  return rustOnly<string>("gc_wrap", j, "gc_wrap", r => r.g, x => typeof x === "string");
}
