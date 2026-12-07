/**
 * ZIER-FRÄSEN: Flächenmuster, erhabene Schrift mit Grat, Profilleiste entlang einer Bahn.
 * Ablauf, Vorschau, Einfügen, Laden und Speichern: src-ui/decoh.rs; Rahmen: src-ui/formwin.rs; gerechnet wird in Rust (deco.rs).
 * Muster und Grat fügen normale Formen ein bzw. stellen sie ein; die Profilleiste baut einen Auftrag. Gestartet wird nichts.
 */
import { wrapProgram, WRAP_TEXTS } from "../gcWrap";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, ascii, tMm } from "../i18n/i18n";
import { state } from "../main";
import { isMill, isPlasma } from "../machineMode";
import { getTools, getTool, DEFAULT_PLUNGE, cutDiameter, stepDia, isBallTip } from "../toolLibrary";
import { createCircle, createPolyline, isClosedShape, makeRectPoints, MM_TO_PIXEL, newId, shapeToPaths } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { checkpoint } from "../editor/history";
import { spindleCode } from "../spindleDir";
import { loadGcodeFromText } from "../machineStream";
import { withPost, postedText, postFileName, postExtensions } from "../post/postExport";
import { profile } from "../view3d/carveSim";
import { cutWidth } from "../pcb/field";
import { TEXTURE_KINDS } from "../deco/texture";
import { dialogCalc, rustOnly } from "../dialogCalc";
import { rustOnly as rustNowOnly, rustNow } from "../wasm/rustNow";
import { MOULD_KINDS } from "../deco/moulding";
import { fBtn, fCheck, fHint, fNum, fSel, openFrame } from "./formWindow";
import { smallStart } from "../rustSmallPaint";
import { loadRustUi } from "../rustUi";

function host() {
  return { t, ascii, tMm, state, isMill, isPlasma, getTools, getTool, DEFAULT_PLUNGE, cutDiameter, stepDia, isBallTip, createCircle, createPolyline,
    isClosedShape, makeRectPoints, MM_TO_PIXEL, newId, shapeToPaths, updateDimensionInputs, checkpoint, spindleCode, loadGcodeFromText, withPost, postedText,
    postFileName, postExtensions, profile, cutWidth, TEXTURE_KINDS, MOULD_KINDS, dialogCalc, rustOnly, rustNowOnly, rustNow, openFrame, fNum, fSel, fCheck,
    fHint, fBtn, smallStart, wrapProgram, WRAP_TEXTS, save, writeText: (p: string, text: string) => writeFile(p, new TextEncoder().encode(text)) };
}

/** Flächenmuster in den ausgewählten geschlossenen Formen */
export async function openTexture(log: (s: string) => void, redraw: () => void) {
  await (await loadRustUi())?.deco_texture(host(), log, redraw);
}

/** Erhabene Schrift mit Grat */
export async function openRidge(log: (s: string) => void, redraw: () => void) {
  await (await loadRustUi())?.deco_ridge(host(), log, redraw);
}

/** Profilleiste entlang der ausgewählten Bahnen */
export async function openMoulding(log: (s: string) => void) {
  await (await loadRustUi())?.deco_moulding(host(), log);
}
