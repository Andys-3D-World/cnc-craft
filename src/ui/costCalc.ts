/**
 * KOSTENRECHNER (Reiter Fräsen/Laser → „Kosten berechnen“)
 *
 * Was kostet das Teil, was sollte es kosten? Maschinenzeit, Material, Arbeit, Extras, Stückzahl, Aufschlag und
 * Mengenrabatt, Preisliste für Material, Export als CSV. Der Ablauf ist in Rust (src-ui/costctl.rs), das Fenster in
 * src-ui/cost.rs, gerechnet wird in calc (op "cost"). Hier bleibt die Brücke (Datei-Dialog und Schreiben über Tauri).
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { layersUsedBy } from "../laserLayers";
import { isLaser } from "../machineMode";
import { t, currentLanguage, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { generateGcodeFull } from "../cam";
import { parseGcodeProgram } from "../sim/gcodeParser";
import { motionLimits } from "../sim/motionLimits";
import { groupBounds, MM_TO_PIXEL } from "../shapeTransform";
import { getStock } from "../stock";
import { calcCost } from "../costCore";
import { dialogCalc } from "../dialogCalc";
export { calcCost, type CostOptions, type CostResult } from "../costCore";

function host() {
  return {
    t, keysWithPrefix, currentLanguage, generateGcodeFull, parseGcodeProgram, motionLimits, groupBounds, MM: MM_TO_PIXEL, getStock,
    isLaser, layersUsedBy, calcCost, dialogCalc, save, writeFile,
  };
}

export async function openCostDialog(shapes: any[], log: (s: string) => void) {
  await (await loadRustUi())?.cost_open(host(), shapes, log);
}

/** das Fenster selbst (Laufzeit und Fläche schon bekannt) – getrennt, damit man es auch ohne G-Code prüfen kann */
export async function openCostWindow(timeS: number, partsM2: number, st: { w: number; h: number }, guess: string, log: (s: string) => void) {
  (await loadRustUi())?.cost_window(host(), timeS, partsM2, st, guess, log);
}
