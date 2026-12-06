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
import { rustDraw } from "./rustLists";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

function escName(s: string): string {
  return String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
}

const LOAD = "__load__";
const TEMPLATE = "__template__";

export function initLanguageMenu(container: HTMLElement | null, log: (s: string) => void) {
  if (!container) return;
  // Schalter „Rust“: Auswahl und Wechseln macht src-ui/topw.rs; Laden und Vorlage (Dateidialog) bleiben hier
  if (options.rust2d) {
    const host = {
      t, globe: icon("globe", 16), langs: () => availableLanguages(), current: () => currentLanguage(), setLanguage: (c: string) => setLanguage(c),
      loadPack: (render: () => void) => loadPack(render, log), saveTemplate: () => saveTemplate(log),
    };
    void loadRustUi().then(ui => ui?.lang_menu_init ? ui.lang_menu_init(container, host) : initLanguageMenuTs(container, log));
    return;
  }
  initLanguageMenuTs(container, log);
}

function initLanguageMenuTs(container: HTMLElement, log: (s: string) => void) {
  const render = () => {
    const langs = availableLanguages();
    // Schalter „Rust“: die Auswahl zeichnet src-ui/smallw.rs (beim Start, bevor Rust geladen ist, noch wie bisher)
    if (!rustDraw("mount_lang_menu", container, {
      globe: icon("globe", 16), tip: t("lang.tip"),
      langs: langs.map(l => ({ code: l.code, label: l.name + (l.complete < 100 ? ` (${l.complete}%)` : ""), sel: l.code === currentLanguage() })),
      loadV: LOAD, load: t("lang.load"), templateV: TEMPLATE, template: t("lang.template"),
    })) container.innerHTML = `
      <span class="lang-ico">${icon("globe", 16)}</span>
      <select id="lang-select" data-tip="${t("lang.tip")}">
        ${langs.map(l => `<option value="${l.code}" ${l.code === currentLanguage() ? "selected" : ""}>${escName(l.name)}${l.complete < 100 ? ` (${l.complete}%)` : ""}</option>`).join("")}
        <option disabled>──────────</option>
        <option value="${LOAD}">➕ ${t("lang.load")}</option>
        <option value="${TEMPLATE}">⬇ ${t("lang.template")}</option>
      </select>`;

    const sel = container.querySelector("#lang-select") as HTMLSelectElement;
    sel.addEventListener("change", async () => {
      const v = sel.value;
      sel.value = currentLanguage();
      if (v === LOAD) await loadPack(render, log);
      else if (v === TEMPLATE) await saveTemplate(log);
      else { setLanguage(v); render(); }
    });
  };

  render();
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
