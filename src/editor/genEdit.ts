/**
 * GENERATOREN STARTEN UND BEARBEITEN (gemeinsam für alle Generatoren) – der Ablauf liegt in Rust (src-ui/genedit.rs).
 *
 * openGenerator: Fenster öffnen; was bei OK neu auf dem Bett liegt, wird als Lauf gekennzeichnet.
 * editRun:       dasselbe Fenster mit den Werten des Laufs; bei OK ersetzen die neuen Teile die alten (ein Rückgängig-Schritt).
 * Hier bleiben die Liste der Generator-Fenster und was Rust aus dem Programm braucht.
 */
import { app, bedSizeMm } from "./editorState";
import { cleanPoints, minWebFor, outsideBed, thinnestWeb } from "../genCheck";
import { MM_TO_PIXEL, shapeToPaths } from "../shapeTransform";
import { getMachineMode } from "../machineMode";
import { bedCount, activeBed, bedShapes } from "./beds";
import { t } from "../i18n/i18n";
import { rustUiNow } from "../rustUi";
import { polishGenDialogSoon } from "../ui/genDialog";
import { carrySettings, checkRun, imageOfShape, readGen, replaceRun, roleOf, tagRun, takeSettings, withSettings, type GenInfo } from "./genRun";
import { openBoxDialog } from "./boxGen";
import { relinkGenerated } from "./linked";
import { checkGenRun, checkRunNow, copy, tagNow, tooBig } from "./genRunRust";
import { importInApp } from "../importers/importRust";
import { openMandalaDialog } from "./mandalaGen";
import { openBirdhouseDialog } from "./birdhouseGen";
import { openOrnamentDialog } from "./ornamentGen";
import { openGearDialog } from "./gearGen";
import { openHingeDialog } from "./hingeGen";
import { openScaleDialog } from "./scaleGen";
import { openJointDialog } from "./jointGen";
import { openShelfDialog } from "./shelfGen";
import { openDividerDialog } from "./dividerGen";
import { openFoldBoxDialog } from "./foldBoxGen";
import { openShapeBoxDialog } from "./shapeBoxGen";
import { openFamilyDialog } from "./familyGen";
import { openCandyHolderDialog } from "./candyHolderGen";
import { openVentDialog } from "./ventGen";
import { openBirthLetterDialog } from "./birthLetterGen";
import { openLetterTopperDialog } from "./letterTopperGen";
import { openPuzzleDialog } from "./puzzleGen";
import { openWordTilesDialog } from "./wordTilesGen";
import { openShadowBoxDialog } from "./shadowBoxGen";
import { openSlotOrnamentDialog } from "./slotOrnamentGen";
import { openNameGenerator } from "./nameGen";
import { openMaterialTestDialog } from "./materialTest";
import { openTestCardDialog } from "./testCardGen";
import { openLabelDialog, openKeychainDialog, openFrameDialog } from "./smallPartsGen";

type Log = (s: string) => void;
type Open = (log: Log, done: () => void) => void;

/** Die Kennungen stehen in Projektdateien – nicht umbenennen */
const GENERATORS: Record<string, Open> = {
  box: openBoxDialog, mandala: openMandalaDialog, birdhouse: openBirdhouseDialog, ornament: openOrnamentDialog,
  gear: openGearDialog, hinge: openHingeDialog, scale: openScaleDialog, joint: openJointDialog, shelf: openShelfDialog,
  divider: openDividerDialog, vent: openVentDialog, birth: openBirthLetterDialog, letterTopper: openLetterTopperDialog,
  puzzle: openPuzzleDialog, wordTiles: openWordTilesDialog, shadowBox: openShadowBoxDialog, slotOrnament: openSlotOrnamentDialog,
  name: openNameGenerator, materialTest: openMaterialTestDialog, foldBox: openFoldBoxDialog, candyHolder: openCandyHolderDialog,
  testCard: openTestCardDialog, shapeBox: openShapeBoxDialog, family: openFamilyDialog,
  label: openLabelDialog, keychain: openKeychainDialog, frame: openFrameDialog
};

function host() {
  return {
    GENERATORS, app, bedSizeMm, cleanPoints, minWebFor, outsideBed, thinnestWeb, MM_TO_PIXEL, shapeToPaths, getMachineMode, bedCount,
    activeBed, bedShapes, t, polishGenDialogSoon, carrySettings, checkRun, imageOfShape, readGen, replaceRun, roleOf, tagRun, takeSettings,
    withSettings, relinkGenerated, checkGenRun, checkRunNow, copy, tagNow, tooBig, importInApp
  };
}

export function openGenerator(type: string, log: Log, finish: () => void) {
  rustUiNow()?.gen_open(host(), type, log, finish);
}

/** Der eine Lauf in dieser Auswahl – null: keiner, mehrere oder unbekannter Generator (z. B. aus einer neueren Version) */
export function runInSelection(sel: any[]): GenInfo | null {
  return rustUiNow()?.gen_run_in_selection(host(), sel) ?? null;
}

export function editRun(gen: GenInfo, log: Log, finish: () => void) {
  rustUiNow()?.gen_edit(host(), gen, log, finish);
}
