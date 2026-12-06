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
import { loadRustUi } from "../rustUi";

export function initLanguageMenu(container: HTMLElement | null, log: (s: string) => void) {
  if (!container) return;
  // Auswahl und Wechseln macht src-ui/topw.rs; Laden und Vorlage (Dateidialog) bleiben hier
  const host = {
    t, globe: icon("globe", 16), langs: () => availableLanguages(), current: () => currentLanguage(), setLanguage: (c: string) => setLanguage(c),
    loadPack: (render: () => void) => loadPack(render, log), saveTemplate: () => saveTemplate(log),
  };
  void loadRustUi().then(ui => ui!.lang_menu_init(container, host));
}

async function loadPack(render: () => void, log: (s: string) => void) {
  try {
    const p = await open({ multiple: false, directory: false, title: t("lang.load"), filters: [{ name: "JSON", extensions: ["json"] }] });
    if (!p) return;
    const path = typeof p === "object" && p !== null ? (p as any).path : p;
    const bytes = await readFile(path);
    const code = addCustomLanguage(new TextDecoder("utf-8").decode(bytes));
    setLanguage(code);
    render();
    log(t("lang.loaded", { name: availableLanguages().find(l => l.code === code)?.name || code }));
  } catch (err) {
    log(`${t("log.error")} ${err instanceof Error ? err.message : String(err)}`);
  }
}

async function saveTemplate(log: (s: string) => void) {
  try {
    const code = currentLanguage();
    const name = availableLanguages().find(l => l.code === code)?.name || code;
    const p = await save({ title: t("lang.template"), defaultPath: `cnc-craft-${code}.json`, filters: [{ name: "JSON", extensions: ["json"] }] });
    if (!p) return;
    await writeFile(String(p), new TextEncoder().encode(translationTemplate(code, name)));
    log(t("lang.templateSaved", { p: String(p) }));
  } catch (err) {
    log(`${t("log.error")} ${String(err)}`);
  }
}
