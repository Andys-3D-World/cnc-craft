/**
 * grblHAL-EINSTELLUNGEN GEGEN RUST PRÜFEN (src-tauri/src/halinfo.rs)
 *
 * Beim Abfragen der Einstellungs-Beschreibungen ($EG, $ES, $ESG) merkt sich grblhalInfo.ts jede Zeile; danach liest Rust
 * dieselben Zeilen und das Fenster vergleicht Einstellungen, Gruppen und welche Zeilen dazugehörten. Benutzt wird weiter,
 * was das Fenster gelesen hat.
 */
import { checkImport, importInApp } from "./importers/importRust.ts";
import { hal } from "./grblhalInfo.ts";

/** Stand nach dem Lesen (wie `halinfo::run`) */
export function halSummary(handled: boolean[]) {
  return JSON.parse(JSON.stringify({ settings: [...hal.settings.values()], groups: [...hal.groups.entries()], handled }));
}

export function checkHalInfo(rec: [string, boolean][] | null) {
  if (!importInApp() || !rec) return;
  checkImport("hal_info_check", { job: { lines: rec.map(r => r[0]) } }, halSummary(rec.map(r => r[1])));
}
