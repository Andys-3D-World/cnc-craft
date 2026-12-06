/**
 * EIN GANZES FRÄSPROGRAMM UM FERTIGE BAHNEN (Foto-V-Carve, Leisten; Planfräsen rechnet das in facing.rs selbst):
 * Überschrift, Werkzeug, G21/G90/G17, sichere Höhe, Spindel an und warten, Bahnen, Spindel aus, Parken, Ende.
 * Gerechnet in Rust (src-wasm/facing.rs, wrap / Befehl gc_wrap). wrapProgramTs ist dieselbe Rechnung für die Tests
 * (tests/gcWrapRust.test.ts); die Fenster behalten ihre bisherige Fassung als Ersatz, falls Rust nicht antwortet.
 */
import { rustNow } from "./wasm/rustNow.ts";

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

/** null = Rust hat nicht geantwortet (dann rechnet das Fenster wie bisher) */
export function wrapProgram(j: WrapJob): string | null {
  const r = rustNow<{ g: string }>("gc_wrap", j);
  return typeof r?.g === "string" ? r.g : null;
}

const SAFE_Z = 5.0; // wie cam.ts

export function wrapProgramTs(j: WrapJob): string {
  const c = (key: string, v: [string, string | number][] = []) => {
    let s = j.texts[key] ?? key;
    for (const [k, x] of v) s = s.split(`{${k}}`).join(String(x));
    return `(${s})`;
  };
  const rpm = Math.round(j.rpm);
  return [
    c(j.head.key, j.head.vals), c("gc.tool", [["name", j.name], ["d", j.d.toFixed(1)]]),
    `G21 ${c("gc.unitMm")}`, `G90 ${c("gc.absolute")}`, "G17", `G0 Z${SAFE_Z.toFixed(2)} ${c("gc.safeZ")}`,
    `${j.spindle} S${rpm} ${c("gc.spindleOn", [["rpm", rpm]])}`, `G4 P3 ${c("gc.spinUp")}`,
    ...j.lines, `M5 ${c("gc.spindleOff")}`, `G0 X0 Y0 ${c("gc.park")}`, `M30 ${c("gc.end")}`
  ].join("\n") + "\n";
}
