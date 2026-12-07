/**
 * PLATINEN-FENSTER (Fräse): Gerber- und Bohrdateien (einzeln oder als ZIP) → Isolationsbahnen, Löcher, Kontur als Formen.
 * Ablauf, Vorschau und Einfügen: src-ui/pcbh.rs, Formular: src-ui/pcb.rs. Gerechnet wird in src/pcb/ bzw. Rust (pcb_isolate).
 * Das Fenster fügt nur Formen ein; gestartet wird nichts.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { state } from "../main";
import { addTool, getTools } from "../toolLibrary";
import { bedSizeMm } from "../editor/editorState";
import { checkpoint } from "../editor/history";
import { createCircle, createPolyline, newId, MM_TO_PIXEL } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { unzipFiles } from "../zipRead";
import { decodeText } from "../importers/common";
import { boardOf, buildDescs, holeMode, holesOff, pickHoleTool, readPcbFile } from "../pcb/pcbJob";
import { bySize } from "../pcb/excellon";
import { gerberBox } from "../pcb/gerber";
import { cutWidth, isolate } from "../pcb/field";
import { importInApp, readInRust } from "../importers/importRust";
import { loadRustUi } from "../rustUi";
import { smallStart } from "../rustSmallPaint";

/** Gehört die Datei ins Platinen-Fenster? (Endung; bei mehrdeutigen Endungen der Inhalt) */
export const PCB_EXTENSIONS = ["gbr", "ger", "gtl", "gbl", "gko", "gm1", "gm3", "gml", "cmp", "sol", "pho", "drl", "xln", "exc", "drd", "zip"];

function host() {
  return { t, keysWithPrefix, state, addTool, getTools, bedSizeMm, checkpoint, createCircle, createPolyline, newId, MM_TO_PIXEL, updateDimensionInputs,
    unzipFiles, decodeText, boardOf, buildDescs, holeMode, holesOff, pickHoleTool, readPcbFile, bySize, gerberBox, cutWidth, isolate, importInApp,
    readInRust, smallStart };
}

export async function openPcb(name: string, bytes: Uint8Array, log: (s: string) => void, redraw: () => void): Promise<void> {
  await (await loadRustUi())?.pcb_open(host(), name, bytes, log, redraw);
}
