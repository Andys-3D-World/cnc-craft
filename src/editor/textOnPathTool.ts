/**
 * TEXT AUF PFAD: Fenster und Übernahme liegen in Rust (src-ui/edtools2.rs), die Buchstaben setzt layoutops.rs.
 *
 * Auswahl: ein Text und eine Kurve (Linie, Bogen, Kreis, Polylinie …). Das Ergebnis bleibt Text: textData und die Kurve
 * (textPath, am ersten Teil der Gruppe) werden mitgespeichert, Doppelklick öffnet dieses Fenster wieder. Die gemerkte Kurve
 * geht beim Verschieben, Drehen und Skalieren mit (shapeTransform.ts); die sichtbare Kurve darf gelöscht werden.
 */
import { app } from "./editorState";
import { checkpoint } from "./history";
import { selectedShapes } from "./selection";
import { livePreview } from "./livePreview";
import { layoutOnPath, orientPath } from "./textOnPath";
import { glyphsForRust, onPathSummary } from "./layoutOpsRust";
import { dialogCalc } from "../dialogCalc";
import { TEXT_DEFAULTS, traceGlyphsWithFont } from "./textTool";
import { traceSingleLine } from "./singleLine";
import { FALLBACK_FONT, resolveFont } from "./fonts";
import { createFontPicker } from "./fontPicker";
import { MM_TO_PIXEL, createPolyline, newId, shapeToPaths } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { rustUiNow } from "../rustUi";
import { t } from "../i18n/i18n";
import { openToolPanel } from "../ui/toolPanel";

let redrawFn: () => void = () => {};
let log: (s: string) => void = () => {};

export function initTextOnPath(redraw: () => void, appendToConsole: (s: string) => void) {
  redrawFn = redraw;
  log = appendToConsole;
}

function host() {
  return {
    app, checkpoint, selectedShapes, livePreview, layoutOnPath, orientPath, glyphsForRust, onPathSummary, dialogCalc,
    TEXT_DEFAULTS, traceGlyphsWithFont, traceSingleLine, FALLBACK_FONT, resolveFont, createFontPicker,
    MM_TO_PIXEL, createPolyline, newId, shapeToPaths, updateDimensionInputs, t, openToolPanel
  };
}

/** Auswahl prüfen und Fenster öffnen */
export function openTextOnPathDialog() {
  rustUiNow()?.text_on_path_open(host(), log, redrawFn, null);
}

/** Vorhandenen Text auf einem Pfad wieder bearbeiten (Doppelklick, siehe textTool.ts) */
export function openTextOnPathEdit(members: any[]) {
  rustUiNow()?.text_on_path_open(host(), log, redrawFn, members);
}
