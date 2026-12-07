/**
 * EINRICHTEBLATT: Fenster in der App mit Drucken und Speichern als HTML-Datei.
 * Bewusst kein eigenes Fenster/iframe (CSP: frame-src none): die Seite liegt über der App, beim Drucken wird nur sie
 * ausgegeben (styles.css @media print). Die gespeicherte Datei geht in jedem Browser, falls Drucken hier nicht klappt.
 * Was aufs Blatt kommt und das Fenster: src-ui/sheeth.rs (Ablauf) und src-ui/sheetw.rs (Seite).
 */
import { readInRust } from "../importers/importRust";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, currentLanguage, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { state } from "../main";
import { streamState } from "../machineStream";
import { generateGcodeFull } from "../cam";
import { machine } from "../machine";
import { getMachineMode } from "../machineMode";
import { getStock } from "../stock";
import { parseGcodeProgram, MOVE_CUT } from "../sim/gcodeParser";
import { motionLimits } from "../sim/motionLimits";
import { getTool, toolForShape, toolNumber } from "../toolLibrary";
import { slotNumber } from "../magazineStore";
import { extraOps } from "../ops";
import { layersUsedBy } from "../laserLayers";
import { cutForShape } from "../plasmaCuts";
import { isKeepOut, keepValues } from "../keepOut";
import { zonesFromShapes } from "../keepOutShapes";
import { limitReport } from "./limitGuard";
import { jobSvg, sheetDocument, summarizeJob, zeroPosition, SHEET_CSS } from "../setupSheet";
import { activeSetup, depthWarnings, pinTool, pinWarnings } from "../twoSidedJob";
import { skinInfo } from "../skinNotes";
import { sideShapes, bedPiece } from "../editor/beds";
import { flipLine, mirrorPoint } from "../twoSided";
import { computeSplit, splitOfBed } from "../splitJob";
import { assemblySvg } from "../splitSheet";
import { issueText } from "./splitPanel";
import { fmtLenU } from "../units";

function host() {
  return { t, currentLanguage, keysWithPrefix, state, streamState, generateGcodeFull, machine, getMachineMode, getStock, parseGcodeProgram, MOVE_CUT,
    motionLimits, getTool, toolForShape, toolNumber, slotNumber, extraOps, layersUsedBy, cutForShape, isKeepOut, keepValues, zonesFromShapes, limitReport,
    jobSvg, sheetDocument, summarizeJob, zeroPosition, SHEET_CSS, activeSetup, depthWarnings, pinTool, pinWarnings, skinInfo, sideShapes, bedPiece,
    flipLine, mirrorPoint, computeSplit, splitOfBed, assemblySvg, issueText, fmtLenU, readInRust, save, writeFile };
}

export async function openSetupSheet(log: (s: string) => void) {
  await (await loadRustUi())?.setup_sheet_open(host(), log);
}
