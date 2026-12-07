/**
 * LASER-TESTKARTE – Fenster mit Vorschau. Rechnung: testCard.ts, Ablesen nach dem Lasern: testCardRead.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens2.rs), das Fenster in src-ui/tc.rs.
 */
import { loadSettings, matchDefaults, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL, newId } from "../shapeTransform";
import { ensureLayer } from "./materialTest";
import { labelLoops } from "../materialGrid";
import { traceSingleLine } from "./singleLine";
import { isLaser } from "../machineMode";
import { machine } from "../machine";
import { keysWithPrefix, t } from "../i18n/i18n";
import { DEFAULT_CARD, LASER_TYPES, PANEL_IDS } from "../testCard";
import { openTestCardRead, latestCardOnBed } from "./testCardRead";
import { loadRustUi } from "../rustUi";

function host() {
  return { loadSettings, saveSettings, matchDefaults, t, keysWithPrefix, app, bedSizeMm, MM_TO_PIXEL, createPolyline, newId, ensureLayer, labelLoops,
    traceSingleLine, isLaser, machine, DEFAULT_CARD, LASER_TYPES, PANEL_IDS, openTestCardRead, latestCardOnBed };
}

export function openTestCardDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.test_card_gen_open(host(), log, done)));
}
