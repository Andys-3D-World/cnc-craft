/**
 * KLEINE RECHNUNGEN NUR IN RUST (src-tauri/src/calcops.rs, im Fenster sofort als WebAssembly)
 *
 * Passt der Fräser in die Schrift (fontFit.ts), die Belastung des Fräsers (cutLoad.ts) und die Kosten eines Auftrags
 * (costCore.ts) rechnet nur Rust. Die Antwort kommt verpackt ({ r }), damit eine gewollte null kein Fehler ist.
 * Die Maske der Schriftprobe geht als Lauflängen hin (abwechselnd 0 und 1, beginnt mit 0) – viel kleiner als die Pixel.
 */
import { rustNow } from "./wasm/rustNow.ts";
import type { CutLoad, LoadTool } from "./cutLoad.ts";

export function maskRuns(mask: Uint8Array): number[] {
  const runs: number[] = [];
  let cur = 0, n = 0;
  for (let i = 0; i < mask.length; i++) {
    const v = mask[i] ? 1 : 0;
    if (v === cur) { n++; continue; }
    runs.push(n); cur = v; n = 1;
  }
  runs.push(n);
  return runs;
}

/** Auftrag wie `calcops::Job` in Rust, sofort gerechnet; ohne Antwort ein Fehler (das Fenster rechnet nicht mehr selbst) */
export function calcNow<T>(job: Record<string, unknown>): T {
  const w = rustNow<{ r: T }>("calc_wrapped", { job });
  if (!w || typeof w !== "object" || !("r" in w)) throw new Error("calc_wrapped: Rust (WebAssembly) is not available");
  return w.r;
}

/** Belastung des Fräsers (Anzeige im Werkzeug-Fenster) */
export function loadNow(g: LoadTool, mat: string, rec: { fz: number; stepZ: number }, spindleW = 0, maxRpm = 0): CutLoad | null {
  return calcNow({ op: "cutLoad", tool: { type: g.type, diameter: g.diameter, flutes: g.flutes, fluteLen: g.fluteLen, rpm: g.rpm, feedrate: g.feedrate, stepZ: g.stepZ },
    material: mat, rec: { fz: rec.fz, stepZ: rec.stepZ }, spindleW, maxRpm });
}
