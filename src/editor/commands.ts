/**
 * BEARBEITEN-BEFEHLE + TASTENKÜRZEL (wie in LightBurn)
 *
 *  Strg+Z / Strg+Y      Rückgängig / Wiederholen (auch Strg+Shift+Z)
 *  Strg+C / X / V       Kopieren / Ausschneiden / Einfügen
 *  Strg+D               Duplizieren
 *  Strg+A               Alles auswählen
 *  Strg+G / Strg+U      Gruppieren / Gruppe auflösen
 *  Strg+Shift+U         In Teile aufteilen (Kontur + Löcher = ein Teil)
 *  Entf / Rücktaste     Löschen
 *  Pfeiltasten          1 mm verschieben (Shift = 10 mm, Alt = 0,1 mm)
 *  V H L R E P A T M    Werkzeuge
 *  Strg+I               Datei importieren (SVG, DXF, PDF, STL, Bild ...)
 *  Strg+E               Zeichnung exportieren (SVG, DXF, PDF, PLT)
 *  Rechtsklick          Menü (ui/contextMenu.ts)
 *  Strg+O / Strg+S      Projekt öffnen / speichern (Strg+Shift+S = speichern unter)
 *  F                    Alles zeigen (Zoom auf Bett)
 *  Leertaste halten     Ansicht verschieben
 *
 * Das alles läuft in Rust (src-ui/edcmd.rs): Befehle, Knöpfe mit data-cmd und die Tastatur. Hier bleiben nur die
 * Werkzeuge, die Rust dafür bekommt (Formen, Auswahl, Rechnungen, Fenster).
 */
import { rustUiNow } from "../rustUi";
import { openShapeLibrary } from "./shapeLibrary";
import { openView3D } from "../ui/view3dDialog";
import { openStlExport } from "../ui/stlExportDialog";
import { openNodeEditor } from "../nodes/nodeEditor";
import { openStencilDialog } from "./stencilTool";
import { app, bedSizeMm } from "./editorState";
import { undo, redo, checkpoint } from "./history";
import { openHealDialog } from "../ui/healDialog";
import { openLongBoard } from "../ui/longBoardDialog";
import { openMoulding, openRidge, openTexture } from "../ui/decoDialogs";
import { openReliefFromSelection } from "../ui/reliefDialog";
import { openKeepOutDialog } from "../ui/keepOutDialog";
import { combine, splitByLines, roundCorners, patternFill, weldAndScore, tileShapes } from "./shapeOps";
import { effectiveLayer, getLayers, setLaserSettings } from "../laserLayers";
import { cutForShape, setPlasmaSettings } from "../plasmaCuts";
import { toolForShape } from "../toolLibrary";
import { getStock } from "../stock";
import { centerOn } from "./dims";
import { toImageUV, splitImage } from "../raster/imageShape";
import { selectedShapes, selectionBounds } from "./selection";
import { setTool, onToolKey, live, updateCursor, pick } from "./tools";
import { offsetOpenPath, sideOf } from "./offsetOpen";
import { readInRust } from "../importers/importRust";
import { rustNow } from "../wasm/rustNow";
import { Holder } from "./linkRust";
import { forRust, opFromSummary, opSumUsable, tilesFromSummary, tileSumUsable, patternFromPlan, patternPlanUsable, applyFillet, filletUsable } from "./shapeOpsRust";
import { joinOpenSummary, path as rustPath, pts as rustPts } from "./pathOpsRust";
import { checkedPartGroups } from "./editMathRust";
import { explodePath, joinOpen } from "./joinExplode";
import { runCommand } from "./cmdLine";
import { options, saveOptions } from "./editorState";
import { openBodyDialog } from "../ui/bodyDialog";
import { initCmdLine, toggleCmdLine, openCmdLine } from "./cmdLine";
import {
  MM_TO_PIXEL, groupBounds, translateShape, cloneShape, newId,
  shapeToPaths, isClosedShape, createPolyline, pathArea, pointInPath, convertToPolyline, updatePolylineBounds
} from "../shapeTransform";
import { openExportMenu, initCanvasMenu } from "../ui/contextMenu";
import { offsetPolygon } from "../polyOffset";
import { openFacingDialog } from "../ui/facingDialog";
import { getMachineMode } from "../machineMode";
import { editRun, openGenerator, runInSelection } from "./genEdit";
import { setGenRefresh } from "./genRun";
import { openTestCardRead } from "./testCardRead";
import { openQrDialog } from "./qrTool";
import { openSerialDialog } from "./serial";
import { openThicknessDialog } from "./thickness";
import { openDogboneDialog } from "./dogbone";
import { openSplitPanel } from "../ui/splitPanel";
import { openReimport } from "../ui/reimportPanel";
import { nestShapesAsync, NEST_ANCHORS } from "./nest";
import { activeBed, addBed, allBedsBounds, bedCount, bedName, bedShapes, moveToBed, nextBedSameMode, switchBed } from "./beds";
import { assignPartGroups } from "./parts";
import { updateDimensionInputs } from "../uiInputs";
import { openStartPage } from "../ui/startPage";
import { importWithDialog, openProjectWithDialog, saveProject } from "../importers/importManager";
import { t } from "../i18n/i18n";
import { openFontTester } from "../ui/fontTester";
import { initEditTools, openCopiesOnPathDialog, openPerforateDialog, openArrayDialog, openCutStartDialog, openDedupeDialog, openPrintCutDialog, openShearDialog, openSimplifyDialog, openToImageDialog, reverseDirection } from "./editTools";
import { isOpenShape, shapesWithSameKey, SIZE_TOL_MM } from "./selectSimilar";
import { openTextOnPathDialog, initTextOnPath } from "./textOnPathTool";
import { setTrimLog } from "./trimTool";
import { distributeDeltas } from "./distribute";
import { initLinks, markLinked, prepareLinkSources, selectFamily, selectOriginal, unlinkSelection } from "./linked";
import { ruleNow } from "../ruleCheckRust";

/** Werkzeuge für Rust – erst beim ersten Gebrauch gebaut (zyklische Importe sind dann fertig) */
function host() {
  return {
    t, MM: MM_TO_PIXEL, SIZE_TOL_MM, NEST_ANCHORS, options, live, pick, Holder,
    app, bedSizeMm, undo, redo, checkpoint, selectedShapes, selectionBounds, setTool, onToolKey, updateCursor,
    cloneShape, newId, translateShape, groupBounds, shapeToPaths, isClosedShape, createPolyline, pathArea, pointInPath,
    convertToPolyline, updatePolylineBounds, updateDimensionInputs, getMachineMode, effectiveLayer, cutForShape, centerOn,
    toImageUV, splitImage, offsetOpenPath, sideOf, readInRust, rustNow, forRust, opFromSummary, opSumUsable,
    tilesFromSummary, tileSumUsable, patternFromPlan, patternPlanUsable, applyFillet, filletUsable, joinOpenSummary,
    rustPath, rustPts, checkedPartGroups, explodePath, joinOpen, runCommand, saveOptions, initCmdLine, toggleCmdLine,
    openCmdLine, openShapeLibrary, openView3D, openStlExport, openNodeEditor, openStencilDialog, openHealDialog,
    openLongBoard, openMoulding, openRidge, openTexture, openReliefFromSelection, openKeepOutDialog, combine, splitByLines,
    roundCorners, patternFill, weldAndScore, tileShapes, getLayers, offsetPolygon, openFacingDialog, editRun, openGenerator,
    runInSelection, setGenRefresh, openTestCardRead, openQrDialog, openSerialDialog, openThicknessDialog, openDogboneDialog,
    openSplitPanel, openReimport, nestShapesAsync, activeBed, addBed, allBedsBounds, bedCount, bedName, bedShapes,
    moveToBed, nextBedSameMode, switchBed, assignPartGroups, importWithDialog, openProjectWithDialog, saveProject,
    openStartPage, openFontTester, initEditTools, openCopiesOnPathDialog, openPerforateDialog, openArrayDialog,
    openCutStartDialog, openDedupeDialog, openPrintCutDialog, openShearDialog, openSimplifyDialog, openToImageDialog,
    reverseDirection, isOpenShape, shapesWithSameKey, openTextOnPathDialog, initTextOnPath, setTrimLog, distributeDeltas,
    initLinks, markLinked, prepareLinkSources, selectFamily, selectOriginal, unlinkSelection, ruleNow, openExportMenu,
    initCanvasMenu, openBodyDialog, setLaserSettings, setPlasmaSettings, toolForShape, getStock,
  };
}

let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.edcmd_host(host()); }
  return u;
}

/** Alle Befehle (Knöpfe, Rechtsklick-Menü, Befehlszeile) – ausgeführt in Rust */
export const commands: Record<string, () => void> = new Proxy({} as Record<string, () => void>, {
  get: (_o, k) => (typeof k === "string" && ui()?.edcmd_has(k) ? () => ui()!.edcmd_run(k) : undefined),
  has: (_o, k) => typeof k === "string" && !!ui()?.edcmd_has(k),
});

/** Kopien mit neuen IDs und eigenen Gruppen, um offsetPx nach rechts unten versetzt. linked = verknüpfte Kopien */
export function makeCopies(source: any[], offsetPx: number, linked = false): any[] {
  return ui()?.edcmd_make_copies(source, offsetPx, linked) ?? [];
}

/** Ansicht so zoomen, dass Bett und alle Formen sichtbar sind */
export function zoomFit() { ui()?.edcmd_zoom_fit(); }

/** Ist etwas zum Einfügen da? (Rechtsklick-Menü) */
export function hasClipboard(): boolean { return !!ui()?.edcmd_has_clipboard(); }

export function initCommands(canvas: HTMLCanvasElement, redraw: () => void, appendToConsole: (t: string) => void) {
  ui()?.edcmd_init(canvas, redraw, appendToConsole);
}
