/**
 * KLEINE RECHNUNGEN GEGEN RUST PRÜFEN (src-tauri/src/calcops.rs)
 *
 * Passt der Fräser in die Schrift (fontFit.ts), Belastung des Fräsers (cutLoad.ts) und Kosten (costCore.ts) rechnet
 * Rust im Hintergrund ein zweites Mal; das Fenster vergleicht. Angezeigt wird weiter das TypeScript-Ergebnis.
 * Die Maske der Schriftprobe geht als Lauflängen hin (abwechselnd 0 und 1, beginnt mit 0) – viel kleiner als die Pixel.
 */
import { checkImport, importInApp } from "./importers/importRust.ts";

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
export function checkCalc(job: Record<string, unknown> & { op: string }, want: unknown) {
  if (importInApp()) checkImport("calc_check", { job }, want);
}
