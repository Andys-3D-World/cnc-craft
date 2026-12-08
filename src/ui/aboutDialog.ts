/**
 * INFO & UPDATES (Knopf ⓘ oben rechts)
 *
 *   - Version, System, Hinweis „Beta“
 *   - Update-Prüfung über GitHub Releases (update/updater.ts):
 *       „Jetzt nach Updates suchen“, automatisch beim Start (einmal am Tag), Beta-Versionen anbieten
 *       neue Version: Änderungen, Download der passenden Datei, Release-Seite, „Überspringen“
 *   - Solange kein Repository eingetragen ist: „Update-Funktion noch nicht aktiviert“
 * Gibt es ein Update, erscheint oben zusätzlich der Knopf „⬆ v…“ (öffnet dieses Fenster).
 * Ablauf: src-ui/abouth.rs, Fenster: src-ui/about.rs. Während ein Auftrag läuft, wird nicht installiert.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { openUrl } from "@tauri-apps/plugin-opener";
import { settingsDir } from "../settingsStore";
import {
  updateRepo, UPDATE_EVENT, updateSettings, saveSettings, updatesEnabled, appInfo, checkForUpdate,
  openDownload, errorText, lastResult, manifestAsset
} from "../update/updater";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { machine } from "../machine";
import { openBugReportDialog } from "./bugReportDialog";
import { loadRustUi, rustUiNow } from "../rustUi";

/** Freiwillige Unterstützung (Ko-fi) */
export const SUPPORT_URL = "https://ko-fi.com/andys3dworld";

function host() {
  return { t, keysWithPrefix, openUrl, settingsDir, updateRepo, UPDATE_EVENT, updateSettings, saveSettings, updatesEnabled, appInfo, checkForUpdate,
    openDownload, errorText, lastResult: () => lastResult, manifestAsset, invoke, listen, jobActive: () => machine.job.active, openBugReportDialog, SUPPORT_URL };
}

export function initAboutDialog(log: (s: string) => void) {
  const ui = rustUiNow();
  if (ui) ui.about_init(host(), log);
  else void loadRustUi().then(u => u?.about_init(host(), log));
}

/** Fenster aus Rust (src-ui/about.rs + abouth.rs) */
export async function openAboutDialog(log: (s: string) => void) {
  await (await loadRustUi())!.about_open(host(), log);
}
