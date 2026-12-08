/**
 * MAKRO-KNÖPFE im Reiter „Maschine“ und das Fenster zum Bearbeiten.
 * Ablauf (Knöpfe, Sperren, Rückfrage, Speichern, Sichern, Einlesen): src-ui/macroh.rs, Fenster: src-ui/macrow.rs.
 * Gesendet wird weiter nur über runMacro/cancelMacro (macroRun.ts).
 * Namen und G-Code kommen nur per textContent/value ins Fenster, nie als HTML.
 */
import { save, open } from "@tauri-apps/plugin-dialog";
import { writeFile, readTextFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { machine, MACHINE_EVENT } from "../machine";
import { MACRO_MAX, MACRO_NAME_MAX, macroLines, macroProblem, macroBlock, sanitizeMacros, buildMacroFile, parseMacroFile } from "../macros";
import { macroRunning, runningMacroId, runMacro, cancelMacro } from "../macroRun";
import { toolChangeBusy } from "../toolChange";
import { probeRunning } from "../probe";
import { askChoice } from "./unsavedDialog";
import { loadRustUi, rustUiNow } from "../rustUi";
import { panelHtml } from "./panelTpl";

const newId = () => "mc" + Date.now().toString(36) + Math.random().toString(36).slice(2, 7);

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function macroPanelHtml(): string {
  return panelHtml("macroPanel", t);
}

const H = {
  t, keysWithPrefix, machine, MACHINE_EVENT, MACRO_MAX, MACRO_NAME_MAX, macroLines, macroProblem, macroBlock, sanitizeMacros, buildMacroFile,
  parseMacroFile, macroRunning, runningMacroId, runMacro, cancelMacro, toolChangeBusy, probeRunning, askChoice, save, open, writeFile, readTextFile, newId,
};

export function initMacroPanel(logFn: (s: string) => void) {
  const now = rustUiNow();
  if (now) now.macro_init(H, logFn);
  else void loadRustUi().then(ui => ui!.macro_init(H, logFn));
}
