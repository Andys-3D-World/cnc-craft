/**
 * WERKZEUGMAGAZIN – Fenster: welche Werkzeuge liegen wo, und (Reihe) wie gewechselt wird. Rechnung: magazine.ts
 * Ablauf des Fensters: src-ui/maghx.rs, Fenster: src-ui/magw.rs. Bewegt wird nur über atcManual (toolChange.ts).
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { rustOnly } from "../wasm/rustNow";
import { machine, MACHINE_EVENT } from "../machine";
import { getTools, toolLabel } from "../toolLibrary";
import { insertRackZone } from "../rackView";
import { drawingZero } from "../drawingZero";
import { cleanOutput, MAX_SLOTS, rackBox, rackRules } from "../magazine";
import { magazine, MAGAZINE_CHANGED, saveMagazine } from "../magazineStore";
import { atcBlocked, atcManual, onToolChange, toolChangeBusy } from "../toolChange";
import { confirmSpindle, spindleKnown, spindleText } from "./magazineStart";
import { reportsInches } from "../units";
import { isMill } from "../machineMode";
import { loadRustUi, rustUiNow } from "../rustUi";

const H = {
  t, keysWithPrefix, rustOnly, machine, MACHINE_EVENT, getTools, toolLabel, insertRackZone, drawingZero, cleanOutput, MAX_SLOTS, rackBox, rackRules,
  magazine, MAGAZINE_CHANGED, saveMagazine, atcBlocked, atcManual, onToolChange, toolChangeBusy, confirmSpindle, spindleKnown,
  spindleText: (n?: number) => spindleText(n), reportsInches, isMill,
};

export function openMagazine(log: (s: string) => void) {
  const now = rustUiNow();
  if (now) now.mag_open(H, log);
  else void loadRustUi().then(ui => ui!.mag_open(H, log));
}
