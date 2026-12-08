/**
 * SPRACHAUSWAHL oben rechts in der Titelleiste.
 *
 * - alle eingebauten Sprachen + selbst geladene Sprachpakete
 * - "Sprachpaket laden…": eine JSON-Datei mit Übersetzungen hinzufügen
 * - "Übersetzungs-Vorlage speichern…": Datei für Übersetzer (alle Texte der aktuellen Sprache,
 *   fehlende auf Englisch) – ausfüllen und wieder laden bzw. ans Projekt schicken
 */
import { open, save } from "@tauri-apps/plugin-dialog";
import { readFile, writeFile } from "@tauri-apps/plugin-fs";
import {
  t, availableLanguages, currentLanguage, setLanguage, addCustomLanguage, translationTemplate
} from "../i18n/i18n";
import { icon } from "./icons";
import { loadRustUi, rustUiNow } from "../rustUi";

export function initLanguageMenu(container: HTMLElement | null, log: (s: string) => void) {
  if (!container) return;
  // Auswahl und Wechseln: src-ui/topw.rs; Laden und Vorlage: src-ui/languageh.rs (Dateidialog und Dateien über diesen host)
  const files = { t, open, save, readFile, writeFile, availableLanguages, currentLanguage, setLanguage, addCustomLanguage, translationTemplate };
  const host = {
    t, globe: icon("globe", 16), langs: () => availableLanguages(), current: () => currentLanguage(), setLanguage: (c: string) => setLanguage(c),
    loadPack: (render: () => void) => rustUiNow()!.lang_load_pack(files, render, log), saveTemplate: () => rustUiNow()!.lang_save_template(files, log),
  };
  void loadRustUi().then(ui => ui!.lang_menu_init(container, host));
}
