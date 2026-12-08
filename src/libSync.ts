/**
 * WERKSTATT-SYNC (Bibliotheken zwischen Büro und Werkstatt gleich halten)
 *
 * Beide Rechner wählen denselben Ordner (NAS/Netzlaufwerk, Dropbox, USB-Stick). Darin legt Rust
 * (libsync.rs) „cnc-craft-sync/tools.json“, „laser.json“ und „plasma.json“ an. Abgleich je Eintrag:
 * der neuere gewinnt, Gelöschtes bleibt gelöscht (Grabsteine, syncStamp.ts). Kein Netzwerk-Suchen,
 * kein offener Port – nur Dateien.
 *
 * Ablauf eines Abgleichs:
 *   1. je Bibliothek: lokaler Stand (+ Grabsteine + Reihenfolge) an Rust -> gemischter Stand zurück
 *      (Rust schreibt ihn gleich in den Ordner, mit Sperre gegen gleichzeitiges Schreiben)
 *   2. ändert sich hier etwas (oder ist es der erste Abgleich): erst eine Sicherung im App-Datenordner
 *      (backups/library-sync-….json, Format wie libraryBackup.ts)
 *   3. Stand übernehmen – die Bibliotheken prüfen alles mit ihrem sanitize
 *
 * Automatisch (wenn eingeschaltet): beim Wechsel ins Fenster, kurz nach Änderungen und jede Minute.
 * Abgeglichen werden nur die Einträge – nicht die Maschinen-Einstellungen und nicht der Standard-Eintrag.
 * Einstellungen unter cnc_craft_sync (Ordner, an/aus, Name dieses Rechners).
 *
 * Der Ablauf läuft in Rust (src-ui/lsync.rs); hier nur die Brücke zu den Bibliotheken.
 */
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { t } from "./i18n/i18n";
import { deviceId, getMeta, saveMeta } from "./syncStamp";
import { getTools, applySyncedTools, TOOLS_CHANGED } from "./toolLibrary";
import { getLayers, applySyncedLayers, LAYERS_CHANGED } from "./laserLayers";
import { getCuts, applySyncedCuts, PLASMA_CHANGED } from "./plasmaCuts";
import { buildLibFile, ALL_KINDS } from "./libraryBackup";
import { rustUiNow } from "./rustUi";

export interface SyncConfig { enabled: boolean; folder: string; name: string }

export const SYNC_CHANGED = "cnc-sync-changed";

const ui = () => rustUiNow();

export function syncConfig(): SyncConfig { return ui()?.sync_config() ?? { enabled: false, folder: "", name: "" }; }
export function syncLastError(): string { return ui()?.sync_last_error() ?? ""; }
export function syncLastTime(): number { return getMeta().lastSync; }
export function syncBusy(): boolean { return !!ui()?.sync_busy(); }
export function setSyncConfig(c: Partial<SyncConfig>) { ui()?.sync_set_config(c); }
/** Ordner über den Dialog wählen (true = gewählt) */
export async function chooseSyncFolder(): Promise<boolean> { return !!(await ui()?.sync_choose_folder()); }
/** Ein Abgleich aller Bibliotheken. manual = auch „alles aktuell“ melden. true = geklappt */
export function syncNow(manual = false): Promise<boolean> { return ui()?.sync_now_js(manual) ?? Promise.resolve(false); }

export function initLibSync(logFn: (s: string) => void) {
  ui()?.sync_init({
    invoke, open, t, deviceId, getMeta, saveMeta, getTools, applySyncedTools, TOOLS_CHANGED, getLayers, applySyncedLayers, LAYERS_CHANGED,
    getCuts, applySyncedCuts, PLASMA_CHANGED, buildLibFile, ALL_KINDS, SYNC_CHANGED
  }, logFn);
}
