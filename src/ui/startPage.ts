/**
 * STARTSEITE: zuletzt benutzte Projekte mit Bild. Beim Start nur, wenn es welche gibt, die Zeichnung leer ist und es nicht
 * abgeschaltet wurde. Über „Datei → Zuletzt benutzt“ jederzeit.
 */
import { t, currentLanguage } from "../i18n/i18n";
import { loadRustUi, rustUiNow } from "../rustUi";
import { state } from "../main";
import { openProjectPath, openProjectWithDialog } from "../importers/importManager";
import { isDirty } from "../editor/projectDirty";
import { RecentItem, recentAllow, recentList, recentRemove } from "../recent";

/** Ablauf in src-ui/starth.rs, die Seite zeichnet src-ui/menuw.rs; Liste, Öffnen und Entfernen kommen über diesen host */
export async function openStartPage(atStart: boolean, items?: RecentItem[]): Promise<void> {
  const host = { t, currentLanguage, state, isDirty, recentList, recentAllow, recentRemove, openProjectPath, openProjectWithDialog };
  await (rustUiNow() ?? await loadRustUi())!.start_page_open(host, atStart, items);
}
