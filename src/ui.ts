/**
 * AUF-/ZUKLAPPBARE ABSCHNITTE – nur noch die Hülle; alles Weitere in Rust (src-ui/sections.rs): Klick auf die Überschrift
 * (.menu-trigger) klappt den Abschnitt, der Zustand wird je Abschnitt gemerkt (cnc_craft_sections).
 */
import { rustUiNow } from "./rustUi";

/** Abschnitt per Programm auf-/zuklappen (z. B. „Verbindung“ nach dem Verbinden). remember = Zustand merken */
export function setSectionOpen(key: string, open: boolean, remember = false) {
  rustUiNow()?.section_open(key, open, remember);
}

export function initCollapsibleMenus() {
  rustUiNow()?.sections_init();
}
