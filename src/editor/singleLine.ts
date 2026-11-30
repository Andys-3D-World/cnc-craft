/**
 * EINZELLINIEN-SCHRIFT (Relief SingleLine, SIL OFL)
 *
 * Normale Schriften bestehen aus Umrissen – zum Gravieren fährt die Maschine dann jeden
 * Buchstaben zweimal ab (außen herum). Eine Einzellinien-Schrift besteht aus offenen Linien:
 * die Maschine fährt jeden Strich nur einmal. Die Linien kommen aus der SVG-Schrift
 * public/fonts/reliefsingleline/ReliefSingleLine-Regular.svg (Glyphen = SVG-Pfade, Y nach oben).
 */
import type { TextParams, TracedText } from "./textTool";
import { singleLineParams } from "./singleLineRust";
import { rustNow } from "../wasm/rustNow";

/** Text als offene Linien (mm, Y nach oben, linke untere Ecke = 0,0) */
export async function traceSingleLine(p: TextParams): Promise<TracedText> {
  // nur noch Rust (singleline.rs als WebAssembly, die Schrift ist dort eingebaut) – die Fassung im Fenster ist gelöscht
  if (typeof p.text !== "string" || p.text.length > 20000) return { loops: [], holes: [], width: 0, height: 0 };
  const r = rustNow<TracedText>("single_line_check", { p: singleLineParams(p) });
  if (r && Array.isArray(r.loops) && r.loops.every(l => Array.isArray(l) && l.every(q => Number.isFinite(q.x) && Number.isFinite(q.y)))) return r;
  throw new Error("single_line_check: Rust (WebAssembly) gave no answer");
}
