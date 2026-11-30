/**
 * KLEINE RECHNUNGEN IN RUST (src-tauri/src/calcops.rs, im Fenster als WebAssembly)
 *
 * Passt der Fräser in die Schrift (fontFit.ts) und die Belastung des Fräsers (cutLoad.ts) rechnet Rust sofort im Fenster;
 * eine unvollständige Antwort gilt nicht, dann rechnet das Fenster (auch ohne WebAssembly).
 * Die Maske der Schriftprobe geht als Lauflängen hin (abwechselnd 0 und 1, beginnt mit 0) – viel kleiner als die Pixel.
 */
import { nowOr } from "./wasm/rustNow.ts";
import { cutLoad, type CutLoad, type LoadTool, type LoadWarn } from "./cutLoad.ts";

const WARNS: LoadWarn[] = ["rub", "fast", "deep", "flute", "power"];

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

/** Auftrag wie `calcops::Job` in Rust; `want` = das TypeScript-Ergebnis */

/** Belastung des Fräsers (Anzeige im Werkzeug-Fenster): Rust rechnet, nur eine vollständige Antwort gilt, sonst das Fenster */
export function loadNow(g: LoadTool, mat: string, rec: { fz: number; stepZ: number }, spindleW = 0, maxRpm = 0): CutLoad | null {
  const job = { op: "cutLoad", tool: { type: g.type, diameter: g.diameter, flutes: g.flutes, fluteLen: g.fluteLen, rpm: g.rpm, feedrate: g.feedrate, stepZ: g.stepZ },
    material: mat, rec: { fz: rec.fz, stepZ: rec.stepZ }, spindleW, maxRpm };
  const fin = (v: unknown) => typeof v === "number" && Number.isFinite(v);
  return nowOr<CutLoad | null>("calc_check", { job }, () => cutLoad(g, mat, rec, spindleW, maxRpm), (r: any) =>
    !!r && fin(r.fz) && fin(r.q) && fin(r.avail) && r.avail >= 0
    && (r.watt === null || (Array.isArray(r.watt) && r.watt.length === 2 && r.watt.every(fin)))
    && Array.isArray(r.warn) && r.warn.every((w: unknown) => (WARNS as readonly unknown[]).includes(w)));
}
