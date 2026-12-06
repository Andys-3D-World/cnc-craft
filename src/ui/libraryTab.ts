/**
 * REITER "WERKZEUGE / LASER-BIBLIOTHEK / PLASMA-BIBLIOTHEK"
 *
 * Ein Reiter für alle drei Bibliotheken:
 *   Fräse  -> Werkzeug-Bibliothek  (ui/toolEditor.ts,   #tool-page)
 *   Laser  -> Laser-Bibliothek     (ui/laserLibPage.ts,  #laser-lib-page)
 *   Plasma -> Plasma-Bibliothek    (ui/plasmaLibPage.ts, #plasma-lib-page)
 *
 * Oben ein Umschalter Fräse / Laser / Plasma: wechselt nur die ANSICHT (data-view am Reiter),
 * der Maschinen-Modus im CAM-Bereich bleibt. Der grüne Punkt zeigt den aktiven Modus.
 * Wechselt man den Maschinen-Modus, springt die Ansicht mit. Zeigt man eine andere Bibliothek
 * als den aktiven Modus, erscheint ein Hinweis mit Knopf „Maschine auf … umschalten“.
 *
 * Rechts die Sicherungs-Leiste (libraryBackup.ts):
 *   ⬇ Exportieren / ⬆ Importieren – nur die gerade gezeigte Bibliothek
 *   🗄 Komplett-Sicherung          – Werkzeuge + Laser + Plasma in einer Datei
 *   ♻ Sicherung laden              – alles aus einer Sicherungsdatei übernehmen
 */
import { t } from "../i18n/i18n";
import { getMachineMode, setMachineMode, MODE_CHANGED, MachineMode } from "../machineMode";
import { exportLibrary, importLibrary, LibKind, ALL_KINDS } from "../libraryBackup";
import { initLaserLibPage, rebuildLaserLibPage } from "./laserLibPage";
import { openSyncDialog, syncStatusText } from "./syncDialog";
import { SYNC_CHANGED } from "../libSync";
import { initLatheLibPage, rebuildLatheLibPage } from "./latheLibPage";
import { initPlasmaLibPage, rebuildPlasmaLibPage } from "./plasmaLibPage";
import { loadRustUi } from "../rustUi";

export function initLibraryTab(log: (s: string) => void) {
  // Umschalter, Hinweis und Knopfleiste macht src-ui/topw.rs; Sichern, Laden und die Bibliotheken bleiben hier
  const host = {
    t, kinds: ALL_KINDS, mode: () => getMachineMode(), setMode: (m: MachineMode) => setMachineMode(m),
    exportLib: (k: LibKind[]) => exportLibrary(k, log), importLib: (k: LibKind[]) => importLibrary(k, log),
    openSync: () => openSyncDialog(), syncStatus: () => syncStatusText(),
    initPages: () => { initLaserLibPage(); initPlasmaLibPage(); initLatheLibPage(); },
    rebuildPages: () => { rebuildLaserLibPage(); rebuildPlasmaLibPage(); rebuildLatheLibPage(); },
    ev: { mode: MODE_CHANGED, sync: SYNC_CHANGED },
  };
  void loadRustUi().then(ui => ui!.lib_tab_init(host));
}
