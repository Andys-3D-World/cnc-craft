/**
 * SIMULATION: welcher Fräser in welchem Abschnitt (zwischen Werkzeugwechseln) steht in den Kommentaren?
 * CNC Craft schreibt den Namen aus der Werkzeug-Bibliothek hinein; andere CAM-Programme oft „D=6.35“.
 *
 * Gerechnet wird in Rust (src-wasm/carvetools.rs, Befehl carve_tools); carveHitsTs ist die bisherige Rechnung und
 * springt ein, solange die WebAssembly-Datei fehlt. tests/carveToolsRust.test.ts vergleicht beide.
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
  return r && Array.isArray(r.head) ? r.head as CarveHit[] : carveHitsTs(lines, names, tpls);
}

export function carveHitsTs(lines: string[], names: string[], tpls: string[]): CarveHit[] {
  const sect = toolSections(lines);
  const count = sect[lines.length] + 1;
  // „Werkzeug: …, Durchmesser 6.0 mm“ (cam.ts) – in jeder eingebauten Sprache
  const dia = tpls.map(s =>
    new RegExp(s.replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace(/\{d\}/g, "(\\d+(?:\\.\\d+)?)").replace(/\{\w+\}/g, ".*?")));
  const out: (CarveHit | undefined)[] = new Array(count).fill(undefined);
  for (let i = 0; i < lines.length; i++) {
    // der Werkzeugwechsel nennt schon den nächsten Fräser
    const k = sect[i + 1] > sect[i] ? sect[i + 1] : sect[i];
    if (out[k] !== undefined) continue;
    const m = lines[i].match(/\(([^)]*)\)|;(.*)$/);
    if (!m) continue;
    const txt = (m[1] ?? m[2] ?? "").toLowerCase();
    const hit = names.findIndex(n => txt.includes(n));
    if (hit >= 0) { out[k] = { lib: hit }; continue; }
    const d = txt.match(/\bd\s*=\s*(\d+(?:\.\d+)?)/) || dia.map(r => txt.match(r)).find(Boolean);
    if (d && parseFloat(d[1]) > 0) {
      const type = /ball/.test(txt) ? "ball" : /chamfer|v-?bit|engrav|spot/.test(txt) ? "vbit" : /drill/.test(txt) ? "drill" : "endmill";
      out[k] = { d: parseFloat(d[1]), type };
    }
  }
  return out.map(x => x ?? null);
}
