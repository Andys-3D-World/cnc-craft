/**
 * MASCHINENART: Fräse, Laser, Plasma, Drehbank oder Plotter (Stift-/Schneideplotter, Rechnung in plotter.rs)
 *
 * Die Art bestimmt:
 *  - welche Abschnitte rechts sichtbar sind (Fräswerkzeuge / Laser-Ebenen / Plasma-Schnitte)
 *  - wie die Formen gezeichnet werden (Fräserbreite / Ebenen-Farben / Schnittspalt + Einstiche)
 *  - welcher G-Code erzeugt wird (cam.ts / laserJob.ts / plasmaJob.ts)
 *
 * Gespeichert in localStorage und in der Projektdatei. Bei Änderung: Ereignis
 * "cnc-machine-mode-changed" und die CSS-Klasse "mode-mill" / "mode-laser" / "mode-plasma" am <body>.
 */
export type MachineMode = "mill" | "laser" | "plasma" | "lathe" | "plotter";
/** All types, in the order of the switch at the top (a new type also goes into src-tauri/src/bedmode.rs) */
export const MODES: MachineMode[] = ["mill", "laser", "plasma", "lathe", "plotter"];
/** Symbol of each type (switch at the top, bed tabs) */
export const MODE_ICON: Record<MachineMode, string> = { mill: "🛠️", laser: "🔦", plasma: "🔥", lathe: "🔩", plotter: "✂️" };

export const MODE_CHANGED = "cnc-machine-mode-changed";
const KEY = "cnc_craft_machine_mode";

let mode: MachineMode = "mill";

export function initMachineMode() {
  try {
    const saved = localStorage.getItem(KEY);
    if (MODES.includes(saved as MachineMode)) mode = saved as MachineMode;
  } catch { /* Standard: Fräse */ }
  applyBodyClass();
}

export function getMachineMode(): MachineMode {
  return mode;
}

export function isLaser(): boolean {
  return mode === "laser";
}

export function isPlasma(): boolean {
  return mode === "plasma";
}

export function isLathe(): boolean {
  return mode === "lathe";
}

/** Plotter: pen plotter or cutting (vinyl) plotter – output comes from Rust (plotter.rs, ui/plotterPanel.ts) */
export function isPlotter(): boolean {
  return mode === "plotter";
}

/** Nur Fräse: alles, was Fräsbahnen erzeugt oder Z als Tiefe versteht */
export function isMill(): boolean {
  return mode === "mill";
}

export function setMachineMode(m: MachineMode) {
  if (!MODES.includes(m)) return;
  if (m === mode) return;
  mode = m;
  try { localStorage.setItem(KEY, m); } catch { /* egal */ }
  applyBodyClass();
  window.dispatchEvent(new CustomEvent(MODE_CHANGED, { detail: { mode } }));
  window.dispatchEvent(new Event("cnc-redraw"));
}

function applyBodyClass() {
  for (const m of MODES) document.body.classList.toggle("mode-" + m, mode === m);
}
