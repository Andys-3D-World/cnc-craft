/**
 * 3D-IMPORT-DIALOG (STL, 3MF, OBJ, STEP): Datei laden -> Ansicht und Schnitthöhe wählen -> als 2D-Konturen einfügen.
 *
 * Farben in der Vorschau:  Blau = Außenkontur, Gelb = Loch, Rot = offene Linie (Modell undicht)
 * Der Ablauf (Einlesen, Fenster, Einfügen) läuft in Rust (src-ui/stlins.rs, Fenster src-ui/stlw.rs); hier nur die Brücke.
 */
import { open, save } from "@tauri-apps/plugin-dialog";
import { readFile, writeFile } from "@tauri-apps/plugin-fs";
import { Viewer3D } from "./view3d/viewer3d";
import { parseStl, weldMesh, stlBody } from "./stlLoader";
import { importInApp, readInRust } from "./importers/importRust";
import { createPolyline, MM_TO_PIXEL, newId } from "./shapeTransform";
import { bedSizeMm } from "./editor/editorState";
import { ensureLayerBefore, getLayers } from "./laserLayers";
import { stampImport, type MeshCut } from "./reimportMatch";
import { updateDimensionInputs } from "./uiInputs";
import { assignPartGroups } from "./editor/parts";
import { checkedPartGroups } from "./editor/editMathRust";
import { parseStep, MODEL_EXTENSIONS } from "./importers/meshImport";
import { meshInRust } from "./importers/meshRust";
import { t } from "./i18n/i18n";
import { openCam3D } from "./ui/cam3dDialog";
import { getMachineMode, isMill } from "./machineMode";
import { fmtLen, fmtLenShort, fmtLenU, unitName } from "./units";
import { loadRustUi, rustUiNow } from "./rustUi";
import { smallBegin, smallPaint, smallStart } from "./rustSmallPaint";

const host = (state: any, redraw: () => void, log: (t: string) => void) => ({
  t, log, state, redraw, open, readFile, parseStl, weldMesh, stlBody, importInApp, readInRust, createPolyline,
  MM_TO_PIXEL, newId, stampImport, updateDimensionInputs, assignPartGroups, checkedPartGroups, parseStep,
  MODEL_EXTENSIONS, meshInRust, openCam3D, isMill, getMachineMode, save, writeFile, Viewer3D, bedSizeMm, ensureLayerBefore, getLayers, fmtLen, fmtLenShort, fmtLenU, unitName, smallBegin, smallPaint, smallStart
});

/** „Zeichnung neu einlesen“: Konturen nicht einfügen, sondern (in Modell-Koordinaten) übergeben; start = Einstellungen vom letzten Mal */
export interface ReimportTarget { start: MeshCut | null; take: (shapes: any[]) => void }

/** 3D-Modell (STL, 3MF, OBJ, STEP) aus bereits gelesenen Bytes öffnen (wird auch vom allgemeinen Import benutzt) */
export async function openStlFromBytes(fileName: string, binary: Uint8Array, state: any, redraw: () => void,
  appendToConsole: (t: string) => void, re?: ReimportTarget) {
  await (rustUiNow() ?? await loadRustUi())!.stl_open_bytes(host(state, redraw, appendToConsole), fileName, binary, re ?? null);
}
