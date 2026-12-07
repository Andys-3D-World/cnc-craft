/**
 * BEARBEITUNGS-WERKZEUGE MIT EIGENEM FENSTER: Anordnung (Raster/Kreis), Kopien auf Strecke, Perforation, Form vereinfachen,
 * Startpunkt und Richtung, Scheren, In Bild umwandeln, Print & Cut, Platte ausrichten (Plasma), doppelte Linien entfernen.
 *
 * Das alles läuft in Rust (src-ui/edtools.rs). Hier bleibt nur die Brücke: die Werkzeuge des Fensters, die Rust aufruft.
 * Print & Cut und Platte ausrichten lesen nur die Position der Maschine, sie schicken nichts.
 */
import { perforate, spotsOnPath } from "./perforate";
import { app, bedSizeMm, screenDist, toWorld } from "./editorState";
import { checkpoint } from "./history";
import { selectedShapes } from "./selection";
import { snapPoint } from "./snap";
import { makeCopies } from "./commands";
import { prepareLinkSources } from "./linked";
import { livePreview } from "./livePreview";
import { gridOffsets, gridStep, polarPlacements } from "./arrayGeom";
import { simplifyPath } from "./simplify";
import { findDuplicates } from "./dedupe";
import { normalizePath, piecesFromSpans } from "./trim";
import { dedupeSummary, path as rustPath } from "./pathOpsRust";
import { dialogCalc } from "../dialogCalc";
import { gridSummary, polarSummary } from "./layoutOpsRust";
import { machineKind } from "./overlay";
import { createImageShape } from "../raster/imageShape";
import { NO_ADJUST, presetSettings } from "../raster/dither";
import { getLayers } from "../laserLayers";
import { rasterPlan } from "./toImage";
import { applyFit, fitProblem, orderMarks, plateFit, plateProblem, twoPointFit } from "./printCut";
import { machine } from "../machine";
import { isLaser, isPlasma } from "../machineMode";
import { cutDirOf, cutMark, cutStartOf, effectiveDirection, fractionAt, isClimb } from "../cutSetting";
import { createPolyline, newId, MM_TO_PIXEL, distanceToShape, groupBounds, rotateShape, shapeBounds, shapeToPaths, shearShape, translateShape, updatePolylineBounds } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { t } from "../i18n/i18n";
import { openToolPanel } from "../ui/toolPanel";
import { icon } from "../ui/icons";
import { esc } from "../setupSheet";
import { rustOnly } from "../wasm/rustNow";
import { rustUiNow } from "../rustUi";

// erst beim ersten Aufruf bauen: commands.ts und dieses Modul laden einander
function host() {
  return {
    t, MM: MM_TO_PIXEL, livePreview, NO_ADJUST, get machine() { return machine; },
    perforate, spotsOnPath, app, bedSizeMm, screenDist, toWorld, checkpoint, selectedShapes, snapPoint, makeCopies, prepareLinkSources,
    gridOffsets, gridStep, polarPlacements, simplifyPath, findDuplicates, normalizePath, piecesFromSpans, dedupeSummary, rustPath,
    dialogCalc, gridSummary, polarSummary, machineKind, createImageShape, presetSettings, getLayers, rasterPlan, applyFit, fitProblem,
    orderMarks, plateFit, plateProblem, twoPointFit, isLaser, isPlasma, cutDirOf, cutMark, cutStartOf, effectiveDirection, fractionAt,
    isClimb, createPolyline, newId, distanceToShape, groupBounds, rotateShape, shapeBounds, shapeToPaths, shearShape, translateShape,
    updatePolylineBounds, updateDimensionInputs, openToolPanel, icon, esc, rustOnly,
  };
}
let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.edtools_host(host()); }
  return u;
}
const open = (name: string) => () => { ui()?.edtools_open(name); };

export function initEditTools(canvas: HTMLCanvasElement, redraw: () => void, appendToConsole: (s: string) => void) {
  ui()?.edtools_init(canvas, redraw, appendToConsole);
}
export const openArrayDialog = open("array");
export const openCopiesOnPathDialog = open("copiesOnPath");
export const openPerforateDialog = open("perforate");
export const openSimplifyDialog = open("simplify");
export const reverseDirection = open("reverse");
export const openCutStartDialog = open("cutStart");
export const openShearDialog = open("shear");
export const openToImageDialog = open("toImage");
export const openPrintCutDialog = open("printCut");
export const openDedupeDialog = open("dedupe");
