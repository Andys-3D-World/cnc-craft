/**
 * LANGE PLATTE (Fräse): das Programm der Zeichnung in Abschnitte teilen, mit Passstiften zum Weiterschieben.
 * Gerechnet wird in longBoard.ts bzw. Rust (longboard.rs); Ablauf, Teilprogramme und Bild: src-ui/longh.rs, Fenster: src-ui/long.rs.
 * Jeder Abschnitt wird einzeln als Auftrag geladen oder gespeichert; gestartet wird nichts.
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, ascii, tMm, keysWithPrefix } from "../i18n/i18n";
import { state } from "../main";
import { isMill } from "../machineMode";
import { rotary } from "../rotary";
import { twoSidedOn } from "../editor/beds";
import { bedSizeMm } from "../editor/editorState";
import { getTools, DEFAULT_PLUNGE, toolForShape, cutDiameter, toolNumber } from "../toolLibrary";
import { probeSettings } from "../probe";
import { rustOnly } from "../wasm/rustNow";
import { generateGcode, generateGcodeFull } from "../cam";
import { spindleCode } from "../spindleDir";
import { toolChangeGcode } from "../toolChange";
import { postCtx } from "../post/postContext";
import { loadGcodeFromText } from "../machineStream";
import { withPost, postedText, postFileName, postExtensions } from "../post/postExport";
import { checkLong, cutBounds, holeLines, pinHits, sections, splitProgram, unsupported } from "../longBoard";
import { dialogCalc } from "../dialogCalc";
import { loadRustUi } from "../rustUi";
import { smallStart } from "../rustSmallPaint";

function host() {
  return { t, ascii, tMm, keysWithPrefix, state, isMill, rotary, twoSidedOn, bedSizeMm, getTools, DEFAULT_PLUNGE, toolForShape, cutDiameter,
    toolNumber, probeSettings, extraOps: (s: any): any[] => rustOnly("mill_ops", { ops: s?.ops ?? null }, "mill ops"), generateGcode, generateGcodeFull, spindleCode, toolChangeGcode, postCtx, loadGcodeFromText, withPost,
    postedText, postFileName, postExtensions, unsupported, cutBounds, holeLines, pinHits, sections, splitProgram, checkLong, dialogCalc, smallStart,
    save, writeFile };
}

export async function openLongBoard(log: (s: string) => void) {
  await (await loadRustUi())?.long_board_open(host(), log);
}
