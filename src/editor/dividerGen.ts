/**
 * FACHTEILER – Fenster (Generatoren): Kistenmaße, Fächer, Material, Spiel, Laser/Fräse.
 * Vorschau zeigt den Einsatz von oben und alle Teile so, wie sie aufs Bett kommen. Geometrie: divider.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens2.rs), das Fenster in src-ui/dv.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { fromBox, DIVIDER_OUTERS } from "../divider";
import { layoutParts } from "../shelf";
import { RELIEFS } from "../joints";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, toShapes, getLayers, getMachineMode, toolForShape,
    fromBox, DIVIDER_OUTERS, layoutParts, RELIEFS };
}

export function openDividerDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.divider_gen_open(host(), log, done)));
}
