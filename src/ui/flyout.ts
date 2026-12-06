/**
 * AUFKLAPPENDE GRUPPEN in den Werkzeugleisten (wie in LightBurn / Photoshop)
 *
 * Ein Knopf steht für mehrere zusammengehörige Werkzeuge oder Befehle. Maus drüber (oder Klick) → die Liste
 * klappt auf, mit Symbol und Namen. Der Name kommt aus dem Hinweis-Text (bis „ – “, „:“ bzw. Klammer), das
 * Tastenkürzel daneben – so gibt es keine zweite Übersetzung.
 *
 *  - Werkzeug-Gruppe: der Knopf zeigt das zuletzt benutzte Werkzeug; Klick schaltet es direkt ein,
 *    auch Tastenkürzel (R, E …) wechseln das Symbol mit
 *  - Befehls-Gruppe: der Knopf hat ein festes Symbol, Klick klappt nur auf
 * Die Knöpfe in der Liste haben wie bisher data-tool / data-cmd und werden von toolsHandler.ts bzw.
 * editor/commands.ts verbunden.
 */
import { t } from "../i18n/i18n";
import type { FlyItem } from "./toolbarTpl";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_fly";
let last: Record<string, string> = {};
try { last = JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch { last = {}; }

/** zuletzt benutztes Werkzeug einer Gruppe (sonst das erste); die Knöpfe selbst baut toolbarTpl.ts.
 *  Frisch gelesen: gemerkt wird es in src-ui/flyw.rs */
export function flyCur(group: string, items: FlyItem[]): string {
  try { last = JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch { /* letzter Stand */ }
  return (items.find(i => i[0] === last[group]) || items[0])[0];
}

/** Name + Tastenkürzel aus dem Hinweis: "Rechteck (R) – Shift = Quadrat" → "Rechteck", "R" */
export function labelOf(tipText: string): { name: string; key: string } {
  // nur echte Tastenkürzel: einzelner Buchstabe, F-Taste oder Strg/Shift/Alt+… (nicht „(Fase)“)
  const key = (tipText.match(/\(((?:Strg|Ctrl|Cmd|Shift|Alt)\+[^()]{1,16}|[A-Z]|F\d{1,2}|Entf|Del)\)/) || [])[1] || "";
  const name = tipText.split(/\s+[–—-]\s+|:\s|\s\(/)[0].trim();
  return { name: name || tipText, key };
}

/** Nach dem Einfügen der Leisten aufrufen (vor toolsHandler/commands ist egal – die binden data-tool/data-cmd selbst) */
export function initFlyouts() {
  // Aufklappen, Namen und gemerkte Werkzeuge macht src-ui/flyw.rs
  void loadRustUi().then(ui => ui!.fly_init((k: string) => t(k)));
}
