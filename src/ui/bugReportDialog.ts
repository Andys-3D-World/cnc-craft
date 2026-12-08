/**
 * FEHLER MELDEN (aus dem ⓘ-Fenster)
 *
 *   - Kurzer Titel, was passiert ist, Schritte, was erwartet war, Bereich + wie schlimm
 *   - Zum Abwählen: Version + System, Maschine/Board/Firmware, letzte 50 Konsolenzeilen
 *     (alles bereinigt – keine IPs, WLAN-Namen/-Passwörter, Benutzernamen in Pfaden; src-ui/bugrep.rs)
 *   - „Auf GitHub öffnen“: Seite „Neues Issue“ im Browser, Felder vorausgefüllt – abschicken tut der Nutzer dort
 *   - „Kopieren“: alles als Markdown in die Zwischenablage (falls der Browser nicht aufgeht)
 * Ablauf: src-ui/bugh.rs, Rechnung: src-ui/bugrep.rs, Fenster: src-ui/bug.rs.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { openUrl } from "@tauri-apps/plugin-opener";
import { appInfo } from "../update/updater";
import { machine, lastBoardInfo } from "../machine";
import { getMachineMode } from "../machineMode";

export async function openBugReportDialog(log: (s: string) => void) {
  await (await loadRustUi())!.bug_open({ t, keysWithPrefix, openUrl, appInfo, machine, lastBoardInfo, getMachineMode }, log);
}
