/**
 * IMPORT-ZENTRALE: Ein Knopf (oder Datei aufs Fenster ziehen) für alle Formate.
 *
 *   Vektoren:  SVG, DXF, PDF, AI (PDF-kompatibel), HPGL/PLT
 *   3D:        STL, 3MF, OBJ, STEP/STP (eigener Dialog zum Schneiden, siehe meshImport.ts)
 *   Bilder:    PNG, JPG, BMP, GIF, WEBP (Nachzeichnen-Dialog)
 *   G-Code:    NC, GCODE, TAP, NGC (als Konturen)
 *   Projekt:   CNCC (eigenes Projektformat)
 *
 * Der Ablauf (Einlesen, Einfügen, Außen/Innen, Projekt speichern/öffnen) läuft in Rust (src-ui/impmgr.rs);
 * hier nur die Brücke zu den Einlese-Programmen und Bibliotheken.
 */
import { loadRustUi, rustUiNow } from "../rustUi";
import { open, save } from "@tauri-apps/plugin-dialog";
import { readFile, writeFile } from "@tauri-apps/plugin-fs";
import { joinPaths, resultBounds, decodeText } from "./common";
import { parseSvg } from "./svgImport";
import { parseDxf } from "./dxfImport";
import { parseHpgl, parseGcode } from "./plotImport";
import { parsePdf } from "./pdfImport";
import { openImageTraceDialog } from "./imageTrace";
import { createImageShape } from "../raster/imageShape";
import { openEngraveDialog } from "../raster/engraveDialog";
import { getMachineMode, isLaser, isMill, MODES } from "../machineMode";
import { openReliefFromImage } from "../ui/reliefDialog";
import { openPcb, PCB_EXTENSIONS } from "../ui/pcbDialog";
import { surelyExcellon } from "../pcb/excellon";
import { noteRecent } from "../recent";
import { openPhotoVcarve } from "../ui/photoVcarveDialog";
import { openStlFromBytes } from "../stlInteraction";
import { traceText } from "../editor/textTool";
import { createPolyline, createCircle, newId, MM_TO_PIXEL, pathArea, pointInPath } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { bedSizeMm } from "../editor/editorState";
import { assignPartGroups } from "../editor/parts";
import { checkedPartGroups } from "../editor/editMathRust";
import { checkpoint } from "../editor/history";
import { t } from "../i18n/i18n";
import { toolsUsedBy, mergeProjectTools } from "../toolLibrary";
import { getLayers, layersUsedBy, mergeProjectLayers } from "../laserLayers";
import { latheSettings, setLatheSettings } from "../lathe/latheJob";
import { cutsUsedBy, mergeProjectCuts } from "../plasmaCuts";
import { allShapes, activeBed, bedsForSave, loadBeds } from "../editor/beds";
import { graphForProject, loadProjectGraph } from "../nodes/graphStore";
import { isDirty, markDirty, markClean, clearRecovery } from "../editor/projectDirty";
import { askChoice, askUnsaved } from "../ui/unsavedDialog";
import { stampImport, cleanImp } from "../reimportMatch";
import { openReimportPanel, knownSources, shapesOf } from "../ui/reimportPanel";

export const IMPORT_EXTENSIONS = {
  vector: ["svg", "dxf", "pdf", "ai", "plt", "hpgl", "hpg"],
  model: ["stl", "3mf", "obj", "step", "stp"],
  image: ["png", "jpg", "jpeg", "bmp", "gif", "webp", "avif"],
  gcode: ["nc", "gcode", "gc", "tap", "ngc", "cnc"],
  pcb: PCB_EXTENSIONS,
  project: ["cncc"]
};
/** „Zeichnung neu einlesen“ geht mit diesen Formaten (nicht mit nachgezeichneten Bildern und G-Code) */
export const REIMPORT_EXTENSIONS = [...IMPORT_EXTENSIONS.vector, ...IMPORT_EXTENSIONS.model];

const HOST = {
  IMPORT_EXTENSIONS, REIMPORT_EXTENSIONS, MODES, MM_TO_PIXEL, t, open, save, readFile, writeFile, joinPaths, resultBounds, decodeText,
  parseSvg, parseDxf, parseHpgl, parseGcode, parsePdf, openImageTraceDialog, createImageShape, openEngraveDialog, getMachineMode,
  isLaser, isMill, openReliefFromImage, openPcb, surelyExcellon, noteRecent, openPhotoVcarve, openStlFromBytes, traceText,
  createPolyline, createCircle, newId, pathArea, pointInPath, updateDimensionInputs, bedSizeMm, assignPartGroups, checkedPartGroups,
  checkpoint, toolsUsedBy, mergeProjectTools, getLayers, layersUsedBy, mergeProjectLayers, latheSettings: () => latheSettings,
  setLatheSettings, cutsUsedBy, mergeProjectCuts, allShapes, activeBed, bedsForSave, loadBeds, graphForProject, loadProjectGraph,
  isDirty, markDirty, markClean, clearRecovery, askChoice, askUnsaved, stampImport, cleanImp, openReimportPanel, knownSources, shapesOf
};
let ctx: any = null;
let told = false;
/** Rust-Teil (Bibliotheken einmal übergeben) – sofort, wenn schon geladen */
function now(): any {
  const u = rustUiNow();
  if (u && !told) { u.imp_host(HOST); if (ctx) u.imp_init(ctx); told = true; }
  return u;
}
const ui = async (): Promise<any> => now() ?? (await loadRustUi(), now());

/** Dateiname des Projekts (für den Fenstertitel), leer wenn noch nie gespeichert */
export function projectName(): string { return now()?.imp_project_name() ?? ""; }

export function initImports(state: any, redraw: () => void, log: (t: string) => void, afterProjectLoad: () => void) {
  ctx = { state, redraw, log, afterProjectLoad };
  now()?.imp_init(ctx);
}

/** Datei-Auswahl für alle Formate */
export async function importWithDialog() { await (await ui()).imp_with_dialog(); }
/** Datei-Inhalt importieren (vom Dialog oder per Drag & Drop) */
export async function importBytes(name: string, bytes: Uint8Array, fullPath?: string) { await (await ui()).imp_bytes(name, bytes, fullPath); }
/** Zeichnung neu einlesen: geänderte Datei wählen, mit den Formen von `source` vergleichen und fragen */
export async function reimportWithDialog(source: string) { await (await ui()).imp_reimport_with_dialog(source); }
/** Inhalt der geänderten Datei mit den Formen von `source` vergleichen; es wird erst nach der Bestätigung etwas geändert */
export async function reimportBytes(source: string, name: string, bytes: Uint8Array) { await (await ui()).imp_reimport_bytes(source, name, bytes); }
/** Alles, was in eine .cncc-Datei gehört (auch für die automatische Sicherung) */
export function projectData(): any { return now()!.imp_project_data(); }
/** Automatische Sicherung: Projekt + Pfad der Datei, zu der es gehört */
export function recoveryText(): string { return now()!.imp_recovery_text(); }
/** Speichern – true, wenn es geklappt hat (false: Dialog abgebrochen oder Fehler) */
export async function saveProject(saveAs: boolean): Promise<boolean> { return (await ui()).imp_save_project(saveAs); }
/** Vor dem Schließen/Öffnen: bei ungespeicherten Änderungen fragen. true = weitermachen */
export async function guardUnsaved(): Promise<boolean> { return (await ui()).imp_guard_unsaved(); }
/** Projekt aus der automatischen Sicherung (nach Absturz) laden – bleibt "ungespeichert" */
export async function restoreRecovered(text: string) { await (await ui()).imp_restore_recovered(text); }
export async function openProjectWithDialog() { await (await ui()).imp_open_project_with_dialog(); }
/** Projekt aus „Zuletzt benutzt“ (recent.ts hat die Datei schon freigegeben) */
export async function openProjectPath(p: string) { await (await ui()).imp_open_project_path(p); }
