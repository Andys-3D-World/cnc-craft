/**
 * SIMULATION: welcher Fräser in welchem Abschnitt (zwischen Werkzeugwechseln) steht in den Kommentaren?
 * CNC Craft schreibt den Namen aus der Werkzeug-Bibliothek hinein; andere CAM-Programme oft „D=6.35“.
 *
 * Gerechnet nur in Rust (src-wasm/carvetools.rs, Befehl carve_tools); ohne Antwort gilt „nichts gefunden“ (Standard-Fräser).
 * tests/carveToolsRust.test.ts vergleicht mit festen Antworten der früheren Rechnung.
 */
import { rustNowBin } from "../wasm/rustNow.ts";
import { toolSections } from "./simCarve.ts";

export type CarveKind3 = "ball" | "vbit" | "drill" | "endmill";
/** je Abschnitt: null = nichts gefunden, lib = Nummer in names, sonst Fräser aus dem Durchmesser */
export type CarveHit = null | { lib: number } | { d: number; type: CarveKind3 };

/**
 * names: Bibliotheks-Namen (ASCII, klein, ohne Rand, die längsten zuerst – der erste passende gewinnt)
 * tpls: eigene Kommentar-Muster (ASCII, klein; {d} = Durchmesser, andere {…} = beliebiger Text)
 */
export function carveHits(lines: string[], names: string[], tpls: string[]): CarveHit[] {
  const h = new TextEncoder().encode(JSON.stringify({ n: lines.length, names, tpls }));
  const body = new TextEncoder().encode(lines.join("\n"));
  const buf = new Uint8Array(4 + h.length + body.length);
  new DataView(buf.buffer).setUint32(0, h.length, true);
  buf.set(h, 4);
  buf.set(body, 4 + h.length);
  const r = rustNowBin("carve_tools", buf);
  if (r && Array.isArray(r.head)) return r.head as CarveHit[];
  console.warn("carve_tools: keine Antwort von Rust – Standard-Fräser");
  return new Array(toolSections(lines)[lines.length] + 1).fill(null);
}
