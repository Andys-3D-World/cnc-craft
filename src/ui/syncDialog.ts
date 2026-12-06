/**
 * WERKSTATT-SYNC: Einstellungs-Fenster (Knopf „🔄 Werkstatt-Sync“ in der Sicherungs-Leiste der Bibliotheken)
 *
 * Gemeinsamer Ordner, an/aus, Name dieses Rechners, „Jetzt abgleichen“, letzter Abgleich.
 * Abgleich selbst: libSync.ts. Das Fenster zeichnet src-ui/sync.rs (fremder Text nur als Text).
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import {
  syncConfig, setSyncConfig, chooseSyncFolder, syncNow, syncLastTime, syncLastError, syncBusy
} from "../libSync";

/** Text für Knopf-Hinweis und Fenster: „Zuletzt abgeglichen: …“ */
export function syncStatusText(): string {
  const c = syncConfig();
  if (!c.folder) return t("sync.noFolder");
  if (syncBusy()) return t("sync.busy");
  const err = syncLastError();
  if (err) return t("sync.lastError", { e: err });
  const last = syncLastTime();
  return last ? t("sync.last", { time: new Date(last).toLocaleString() }) : t("sync.never");
}

export function openSyncDialog() {
  // das Fenster zeichnet Rust (src-ui/sync.rs); Ordner wählen und Abgleichen bleiben hier
  void loadRustUi().then(ui => {
    document.getElementById("sync-overlay")?.remove();
    const texts = Object.fromEntries([...keysWithPrefix("sync."), "dlg.close"].map(k => [k, t(k)]));
    ui!.open_sync_dialog(JSON.stringify(texts), {
      state: () => { const c = syncConfig(); return JSON.stringify({ folder: c.folder || "", name: c.name, enabled: c.enabled, status: syncStatusText(), err: !!syncLastError(), busy: syncBusy() }); },
      choose: (cb: () => void) => { chooseSyncFolder().then(ok => { if (ok) cb(); }).catch(e => window.alert(String(e))); },
      setName: (name: string) => setSyncConfig({ name }),
      setEnabled: (on: boolean) => { setSyncConfig({ enabled: on }); if (syncConfig().enabled) void syncNow(false); },
      syncNow: (name: string) => { setSyncConfig({ name }); void syncNow(true); }
    });
  });
}
