/**
 * AUFTRAG-WERKZEUGE (Reiter „Maschine“ und „Laser“)
 *
 *  - ▢ Rahmen abfahren: fährt mit ausgeschaltetem Laser einmal um den Auftrag herum,
 *    damit man sieht, ob er aufs Material passt (wie „Frame“ in LightBurn).
 *    Nimmt den geladenen Job, sonst die aktuelle Zeichnung.
 *    GRBL: G0-Fahrten in Werkstück-Koordinaten. Ruida: Maschine fährt die Ecken nacheinander an.
 *  - 💾 .rd speichern: Auftrag als Ruida-Datei (für den USB-Stick am Laser, RDWorks, LightBurn)
 */
import { save } from "@tauri-apps/plugin-dialog";
import { t } from "../i18n/i18n";
import { machine, canCommand, sendAndWait, exportRd } from "../machine";
import { streamState } from "../machineStream";
import { generateGcodeFull, type GcodeResult } from "../cam";
import { state } from "../main";
import { rotary } from "../rotary";
import { isLaser, isLathe, isPlasma } from "../machineMode";
import { openSetupSheet } from "./setupSheetDialog";
import { openToolPanel, rowCss } from "./toolPanel";
import { esc } from "../setupSheet";
import { type JobAnchor } from "../jobOrigin";
import { activeSetup } from "../twoSidedJob";
import { loadedJobSide } from "../jobFlow";
import { viewSide } from "../editor/beds";
import { ruleMust } from "../ruleCheckRust";
import { loadRustUi } from "../rustUi";

interface Bounds { x0: number; y0: number; x1: number; y1: number }

/** Der geladene Job, sonst der G-Code der Zeichnung (made = sein Ergebnis mit Hinweisen; none = Meldung, wenn es keinen gibt) */
async function currentLines(): Promise<{ lines: string[]; label: string; made: GcodeResult | null; none: string }> {
  if (streamState.loadedLines.length) return { lines: streamState.loadedLines, label: streamState.label, made: null, none: "" };
  const made = await generateGcodeFull(state.shapes);
  return { lines: made.gcode ? made.gcode.split("\n") : [], label: t("sim.currentDesign"), made, none: made.none };
}

/** Prüfen, Rahmen, Bezugspunkt-Fenster und .rd-Ablauf laufen in Rust (src-ui/jobtoolw.rs).
 *  Senden, G-Code des Auftrags, Dateidialog und .rd-Export bleiben hier und werden über diesen host gerufen. */
function jobToolsHost(log: (s: string) => void) {
  return {
    t, log, machine, rotary, rowCss, esc, canCommand, sendAndWait, exportRd, isLaser, isLathe, isPlasma, openToolPanel, save,
    currentLines,
    backSide: () => !!activeSetup() && (streamState.loadedLines.length ? loadedJobSide() : viewSide()) === "back",
    hereCmd: (b: Bounds, anchor: JobAnchor) => ruleMust<string>(["jobHereCommand", { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 }, anchor], r => typeof r === "string" && /^G10 L20 P0 X-?\d+\.\d{3} Y-?\d+\.\d{3}$/.test(r)),
    redraw: () => window.dispatchEvent(new Event("cnc-redraw")),
    openSetupSheet: () => openSetupSheet(log)
  };
}

export function initJobTools(log: (s: string) => void) {
  void loadRustUi().then(ui => ui!.job_tools_init(jobToolsHost(log)));
}
