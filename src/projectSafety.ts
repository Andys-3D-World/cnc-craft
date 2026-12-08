/**
 * PROJEKT NICHT VERLIEREN
 *
 *  - Fenstertitel zeigt "● " vor dem Namen, solange es ungespeicherte Änderungen gibt
 *  - Fenster schließen (roter Knopf, Cmd+W, Cmd+Q, Alt+F4): bei Änderungen fragen
 *    "Speichern / Nicht speichern / Abbrechen". Den laufenden Job hält Rust danach sicher an
 *    (lib.rs: close_all bei WindowEvent::Destroyed)
 *  - Automatische Sicherung: alle 90 s (nur wenn sich seitdem etwas geändert hat) in den App-Datenordner
 *    (store.rs, recovery.json). Bei normalem Schließen/Speichern wird sie gelöscht – liegt sie beim Start
 *    noch da, ist das Programm abgestürzt -> "Wiederherstellen?"
 * Der Ablauf läuft in Rust (src-ui/projsafe.rs); hier nur die Brücke zu den Modulen.
 */
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { t, currentLanguage } from "./i18n/i18n";
import { isDirty, changeCount, onDirtyChange, markClean, clearRecovery } from "./editor/projectDirty";
import { guardUnsaved, projectName, recoveryText, restoreRecovered } from "./importers/importManager";
import { askChoice } from "./ui/unsavedDialog";
import { openStartPage } from "./ui/startPage";
import { flushSettings } from "./settingsStore";
import { loadRustUi, rustUiNow } from "./rustUi";

export async function initProjectSafety(log: (s: string) => void) {
  const host = {
    invoke, getCurrentWindow, t, currentLanguage, isDirty, changeCount, onDirtyChange, markClean, clearRecovery, guardUnsaved, projectName,
    recoveryText, restoreRecovered, askChoice, openStartPage, flushSettings
  };
  await (rustUiNow() ?? await loadRustUi())!.project_safety_init(host, log);
}
