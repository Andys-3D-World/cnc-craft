/**
 * WERKSTATT-SYNC: Einstellungs-Fenster (Knopf „🔄 Werkstatt-Sync“ in der Sicherungs-Leiste der Bibliotheken)
 *
 * Gemeinsamer Ordner, an/aus, Name dieses Rechners, „Jetzt abgleichen“, letzter Abgleich.
 * Abgleich selbst: libSync.ts. Ablauf: src-ui/synch.rs, Fenster: src-ui/sync.rs (fremder Text nur als Text).
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi, rustUiNow } from "../rustUi";
import {
  syncConfig, setSyncConfig, chooseSyncFolder, syncNow, syncLastTime, syncLastError, syncBusy
} from "../libSync";

const H = { t, keysWithPrefix, syncConfig, setSyncConfig, chooseSyncFolder, syncNow, syncLastTime, syncLastError, syncBusy };

/** Text für Knopf-Hinweis und Fenster: „Zuletzt abgeglichen: …“ */
export function syncStatusText(): string {
  return rustUiNow()?.sync_status_text(H) ?? "";
}

export function openSyncDialog() {
  void loadRustUi().then(ui => ui!.sync_dialog_open(H));
}
