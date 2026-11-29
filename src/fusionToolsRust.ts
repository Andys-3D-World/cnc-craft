/**
 * FUSION-360-WERKZEUGE GEGEN RUST PRÜFEN (src-tauri/src/fusiontools.rs)
 *
 * Beim Einlesen einer Fusion-Bibliothek liest Rust dieselbe Liste ein zweites Mal; das Fenster vergleicht. Übernommen
 * werden weiter die Werkzeuge des Fensters.
 */
import { checkImport, importInApp } from "./importers/importRust.ts";
import { fusionToTools, isFusionLibrary } from "./fusionTools.ts";

/** Antwort wie `fusiontools::run` */
export function fusionSummary(data: unknown, material: string) {
  const r = fusionToTools(data, material);
  return JSON.parse(JSON.stringify({ isLibrary: isFusionLibrary(data), tools: r.tools, skipped: r.skipped }));
}

export function checkFusionTools(data: unknown, material: string) {
  if (!importInApp()) return;
  try { checkImport("fusion_tools_check", { job: { data, material } }, fusionSummary(data, material)); } catch { /* nicht vergleichbar */ }
}
