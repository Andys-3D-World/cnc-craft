/**
 * SICHERUNG DER BIBLIOTHEKEN (Export / Import)
 *
 * Fräswerkzeuge, Laser-Ebenen und Plasma-Schnitte liegen nur im Programm-Speicher (localStorage).
 * Nach einer Neuinstallation, auf einem zweiten Rechner oder zum Weitergeben lassen sie sich
 * als Datei sichern und wieder einlesen.
 *
 * Dateiformat (JSON, Endung .json):
 *   {
 *     "format": "cnc-craft-library", "version": 1, "app": "CNC Craft 0.2.0", "created": "2026-…",
 *     "tools":  { "tools": [...],  "settings": {...}, "active": "t1", "profiles": [...] },   // Fräse (mit Fräs-Profilen)
 *     "laser":  { "layers": [...], "settings": {...}, "active": "L1" },   // Laser
 *     "plasma": { "cuts": [...],   "settings": {...}, "active": "P1" }    // Plasma
 *   }
 * Eine Datei kann einen oder alle drei Teile enthalten (Einzel-Export bzw. Komplett-Sicherung).
 * Fräswerkzeuge lassen sich außerdem aus Fusion-360-Bibliotheken einlesen (.tools / .json, siehe fusionTools.ts).
 * Beim Einlesen werden nur bekannte Felder übernommen und alle Werte geprüft (sanitize).
 *
 * Einlesen, zwei Arten:
 *   Hinzufügen – fehlende Einträge kommen dazu, gleiche werden übersprungen, Einstellungen bleiben
 *   Ersetzen   – Liste, Einstellungen und Standard-Eintrag werden durch die aus der Datei ersetzt
 *
 * Zusammenstellen, Lesen, Übernehmen, Speichern und Öffnen laufen in Rust (src-ui/libbak.rs); hier nur die Brücke.
 */
import { rustUiNow } from "./rustUi";
import { save, open } from "@tauri-apps/plugin-dialog";
import { writeFile, readTextFile, readFile } from "@tauri-apps/plugin-fs";
import { t } from "./i18n/i18n";
import { exportToolLibrary, importToolLibrary, getTools, toolSettings } from "./toolLibrary";
import { isFusionLibrary, unzipJson } from "./fusionTools";
import { fusionTools } from "./fusionToolsRust";
import { exportLaserLibrary, importLaserLibrary, getLayers } from "./laserLayers";
import { exportPlasmaLibrary, importPlasmaLibrary, getCuts } from "./plasmaCuts";
import { exportLatheLibrary, importLatheLibrary, latheTools } from "./lathe/latheJob";
import { appInfo } from "./update/updater";
import { exportMillProfiles, importMillProfiles } from "./millProfiles";

export type LibKind = "tools" | "laser" | "plasma" | "lathe";
export const ALL_KINDS: LibKind[] = ["tools", "laser", "plasma", "lathe"];

export interface LibFile {
  format: string;
  version: number;
  app?: string;
  created?: string;
  tools?: { tools: any[]; settings?: any; active?: string | null; profiles?: any[] };
  laser?: { layers: any[]; settings?: any; active?: string | null };
  plasma?: { cuts: any[]; settings?: any; active?: string | null };
  lathe?: { tools: any[] };
  /** aus einer Fusion-360-Bibliothek: so viele Einträge waren keine passenden Fräser (Halter, Taster …) */
  fusionSkipped?: number;
}

const host = () => ({
  save, open, writeFile, readTextFile, readFile, t, exportToolLibrary, importToolLibrary, getTools, toolSettings, isFusionLibrary, unzipJson,
  fusionTools, exportLaserLibrary, importLaserLibrary, getLayers, exportPlasmaLibrary, importPlasmaLibrary, getCuts, exportLatheLibrary,
  importLatheLibrary, latheTools: () => latheTools, appInfo, exportMillProfiles, importMillProfiles
});
const ui = () => rustUiNow();

/** Sicherung der gewünschten Teile zusammenstellen */
export function buildLibFile(kinds: LibKind[], appName = "CNC Craft"): LibFile {
  const u = ui();
  if (!u) throw new Error("no-rust-ui");
  return u.lib_build_file(host(), kinds, appName);
}
/** Bibliothek(en) als Datei speichern */
export async function exportLibrary(kinds: LibKind[], log: (s: string) => void) { await ui()?.lib_export(host(), kinds, log); }
/**
 * Datei wählen und einlesen. kinds = welche Teile hier übernommen werden dürfen
 * (Einzel-Import: nur der Teil der aktuellen Seite, Sicherung laden: alle).
 */
export async function importLibrary(kinds: LibKind[], log: (s: string) => void) { await ui()?.lib_import(host(), kinds, log); }
