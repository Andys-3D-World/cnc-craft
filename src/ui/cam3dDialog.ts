/**
 * 3D-FRÄSEN – Dialog (aus dem 3D-Import: „3D-Fräsen“)
 *
 * Links: Lage und Größe auf dem Bett, Modellhöhe, Materialdicke, Werkzeug + Werte fürs Schruppen und Schlichten.
 * Rechts: 3D-Ansicht – vor dem Rechnen das Modell auf dem Bett, danach das Fräsergebnis aus dem fertigen G-Code.
 * Ablauf (Werte, Warnungen, Ansicht, Rechnen, Laden/Speichern): src-ui/c3dh.rs, Fenster: src-ui/cam3dw.rs.
 * Hier nur der host: die Bahnen rechnet weiter der App-Kern (cam3d.rs / rotary3d.rs), den G-Code schreibt `gcode3d` (cam3d.ts).
 * Geladen wird nur, gestartet wird nichts.
 */
import { isLathe } from "../machineMode";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t } from "../i18n/i18n";
import { Viewer3D } from "../view3d/viewer3d";
import { carve } from "../view3d/carveSim";
import { carveScene, extrude, materialTop, cylinderCarveScene } from "../view3d/scenes";
import { lookOn } from "../view3d/look";
import { MATERIALS, MATERIAL_GROUPS, materialView } from "../materialView";
import { getTools, cutDiameter, isBallTip, stepDia } from "../toolLibrary";
import { loadGcodeFromText } from "../machineStream";
import { openFacingDialog } from "./facingDialog";
import { loadModel3d, computePaths3d, cancelPaths3d, gcode3d, stats3d, computeRotaryField, cutterShape } from "../cam3d";
import { rotary, setRotary, applyRotary, rotaryCheck } from "../rotary";
import { axesToMachine } from "../rotaryWrap";
import { HeightField, detailLoss } from "../relief/heightField.ts";
import { meshForRotary } from "../rotary3d";
import { pathsFromRaw, rotaryRun, turnedFromRaw } from "../rotary3dRust";
import { withPost, postedText, postFileName, postExtensions } from "../post/postExport";
import { loadRustUi, rustUiNow } from "../rustUi";

/** Vom Relief-Dialog: Lage, Materialdicke, leichtes Modell für die Ansicht und das Höhenfeld für die Detail-Warnung */
export interface ReliefPreset { x0?: number; y0?: number; thick: number; preview: Float32Array; field: HeightField }

const H = {
  t, isLathe, save, writeFile, Viewer3D, carve, carveScene, extrude, materialTop, lookOn, MATERIALS, MATERIAL_GROUPS, materialView, getTools,
  loadGcodeFromText, openFacingDialog, loadModel3d, computePaths3d, cancelPaths3d, gcode3d, stats3d, computeRotaryField, cutterShape,
  cylinderCarveScene, cutDiameter, isBallTip, stepDia, rotary: () => rotary, setRotary, applyRotary, rotaryCheck, axesToMachine, detailLoss,
  meshForRotary, pathsFromRaw, rotaryRun, turnedFromRaw, withPost, postedText, postFileName, postExtensions,
};

/**
 * @param name  Dateiname (nur Anzeige und G-Code-Kommentar)
 * @param pos   Dreiecke (9 Werte je Dreieck), schon in der gewählten Blickrichtung: z = Höhe
 * @param relief  Relief aus Bild/Vektoren (ui/reliefDialog.ts): bleibt im Rechteck, nicht rundherum freifräsen
 */
export async function openCam3D(name: string, pos: Float32Array, log: (s: string) => void, relief?: ReliefPreset) {
  const ui = rustUiNow() ?? await loadRustUi();
  await ui!.cam3d_open(H, name, pos, log, relief);
}
