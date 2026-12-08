/**
 * $$-EINSTELLUNGEN – verständlich erklärt (Reiter "Einstellungen ($$)")
 *
 *  - alle GRBL-1.1-Einstellungen mit Name, Einheit und Erklärung in Klartext
 *  - Achsen als Tabelle (Schritte/mm, max. Geschwindigkeit, Beschleunigung, Verfahrweg)
 *  - Ja/Nein als Haken, Achsen-Masken ($3, $23 …) als X/Y/Z-Haken
 *  - geänderte Werte werden markiert und erst mit "Schreiben" an die Maschine geschickt
 *  - Sichern in eine Datei / Wiederherstellen aus einer Datei
 *  - Werkseinstellung: $RST=$ (Einstellungen), $RST=# (Nullpunkte), $RST=* (alles) – vorher automatisch sichern
 *  - Schritte/mm-Rechner: Soll-Strecke fahren, nachmessen, neuen Wert übernehmen
 *  - unbekannte Einstellungen (grblHAL, FluidNC …) werden trotzdem angezeigt und sind änderbar
 */
import { save, open } from "@tauri-apps/plugin-dialog";
import { writeFile, readTextFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { machine, MACHINE_EVENT, sendAndWait, send, errorText, canCommand, fmtBuildDate, activeMachineId } from "../machine";
import { hal, resetHal, flushHal, swapHal, startHalRecord, takeHalRecord } from "../grblhalInfo";
import { halInfoNow } from "../halinfoRust";
import { loadRustUi, rustUiNow } from "../rustUi";

// Der ganze Reiter läuft in Rust (src-ui/settingsh.rs, gezeichnet von src-ui/settingsw.rs). Hier nur die Brücke.

export function initSettingsPage(logFn: (s: string) => void) {
  const H = {
    t, keysWithPrefix, machine, MACHINE_EVENT, sendAndWait, send, errorText, canCommand, fmtBuildDate, activeMachineId,
    hal, resetHal, flushHal, swapHal, startHalRecord, takeHalRecord, halInfoNow, save, open, writeFile, readTextFile,
  };
  const start = (ui: any) => ui.sp_init(H, logFn);
  const now = rustUiNow();
  if (now) start(now);
  else void loadRustUi().then(ui => { if (ui) start(ui); });
}
