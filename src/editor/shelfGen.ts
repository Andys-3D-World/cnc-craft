/**
 * STECKREGAL – Fenster (Generatoren): Maße, Anzahl Böden, Materialdicke, Spiel, Fräser + Dogbones, Füße.
 * Vorschau zeigt das Regal von vorne und alle Teile so, wie sie aufs Bett kommen (Reihen in Bettbreite).
 * Geometrie: shelf.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens1.rs), das Fenster in src-ui/shelf.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { layoutParts } from "../shelf";
import { RELIEFS } from "../joints";

function host() {
  return { loadSettings, saveSettings, t, icon, app, bedSizeMm, MM_TO_PIXEL, newId, toShapes, getLayers, getMachineMode, toolForShape, layoutParts, RELIEFS };
}

export function openShelfDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.shelf_gen_open(host(), log, done)));
}
