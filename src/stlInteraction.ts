/**
 * 3D-IMPORT-DIALOG (STL, 3MF, OBJ, STEP): Datei laden -> Ansicht und Schnitthöhe wählen -> als 2D-Konturen einfügen.
 *
 * Farben in der Vorschau:  Blau = Außenkontur, Gelb = Loch, Rot = offene Linie (Modell undicht)
 * Der Ablauf (Einlesen, Fenster, Einfügen) läuft in Rust (src-ui/stlins.rs, Fenster src-ui/stlw.rs); hier nur die Brücke.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { parseStl, weldMesh, viewCoords, stlBody } from "./stlLoader";
import { importInApp, readInRust } from "./importers/importRust";
import { createPolyline, MM_TO_PIXEL, newId } from "./shapeTransform";
import { applyPt } from "./linkedCopies";
import { stampImport, type MeshCut } from "./reimportMatch";
import { updateDimensionInputs } from "./uiInputs";
import { assignPartGroups } from "./editor/parts";
import { checkedPartGroups } from "./editor/editMathRust";
import { parseStep, MODEL_EXTENSIONS } from "./importers/meshImport";
import { meshInRust } from "./importers/meshRust";
import { t } from "./i18n/i18n";
import { openCam3D } from "./ui/cam3dDialog";
import { isMill } from "./machineMode";
import { fmtLen, fmtLenShort, fmtLenU, unitName } from "./units";
import { loadRustUi, rustUiNow } from "./rustUi";
import { smallBegin, smallPaint, smallStart } from "./rustSmallPaint";

const host = (state: any, redraw: () => void, log: (t: string) => void) => ({
  t, log, state, redraw, open, readFile, parseStl, weldMesh, viewCoords, stlBody, importInApp, readInRust, createPolyline,
  MM_TO_PIXEL, newId, applyPt, stampImport, updateDimensionInputs, assignPartGroups, checkedPartGroups, parseStep,
  MODEL_EXTENSIONS, meshInRust, openCam3D, isMill, fmtLen, fmtLenShort, fmtLenU, unitName, smallBegin, smallPaint, smallStart
});

export function setupStlLoader(btn: HTMLElement | null, state: any, redraw: () => void, appendToConsole: (t: string) => void) {
  if (!btn) return;
  void loadRustUi().then(ui => ui!.stl_loader_setup(btn, host(state, redraw, appendToConsole)));
}

/** „Zeichnung neu einlesen“: Konturen nicht einfügen, sondern (in Modell-Koordinaten) übergeben; start = Einstellungen vom letzten Mal */
export interface ReimportTarget { start: MeshCut | null; take: (shapes: any[]) => void }

/** 3D-Modell (STL, 3MF, OBJ, STEP) aus bereits gelesenen Bytes öffnen (wird auch vom allgemeinen Import benutzt) */
export async function openStlFromBytes(fileName: string, binary: Uint8Array, state: any, redraw: () => void,
  appendToConsole: (t: string) => void, re?: ReimportTarget) {
  await (rustUiNow() ?? await loadRustUi())!.stl_open_bytes(host(state, redraw, appendToConsole), fileName, binary, re ?? null);
}
