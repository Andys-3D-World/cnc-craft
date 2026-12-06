/**
 * ❤️ UNTERSTÜTZEN – freiwillig und unaufdringlich
 *
 *  - ❤️-Knopf oben rechts: kleines Fenster mit Ko-fi und GitHub Sponsors
 *  - kleiner Hinweis unten rechts nach dem 5., 25. und 100. fertigen Job (nie öfter, nie mitten in der Arbeit),
 *    mit „Nicht mehr anzeigen“
 *  - keine Funktion hängt davon ab – alles bleibt für alle frei
 */
import { openUrl } from "@tauri-apps/plugin-opener";
import { t } from "../i18n/i18n";
import { MACHINE_EVENT } from "../machine";
import { loadRustUi } from "../rustUi";

export const KOFI_URL = "https://ko-fi.com/andys3dworld";
export const SPONSORS_URL = "https://github.com/sponsors/Andys-3D-World";

async function open(url: string) {
  try { await openUrl(url); } catch { window.open(url, "_blank"); }
}

export function initSupport() {
  // Knopf, kleines Fenster, Hinweis und Job-Zähler macht src-ui/topw.rs
  const host = { t, openUrl: (u: string) => open(u), kofi: KOFI_URL, sponsors: SPONSORS_URL, machineEvent: MACHINE_EVENT };
  void loadRustUi().then(ui => ui!.support_init(host));
}
