/**
 * HOLZVERBINDUNGEN – Fenster (Generatoren): Fingerzinken (Ecke) oder Schwalbenschwanz (Platten Stoß an Stoß).
 * Fräser-Ø kommt vom aktiven Werkzeug (Fräse) bzw. 0 (Laser). Vorschau zeigt beide Teile ineinander, „Aufs Bett“ legt
 * sie mit 10 mm Abstand nebeneinander (je eine Gruppe). Geometrie: joints.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens1.rs), das Fenster in src-ui/joint.rs.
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
import { JOINT_KINDS, RELIEFS } from "../joints";

function host() {
  return { loadSettings, saveSettings, t, icon, app, bedSizeMm, MM_TO_PIXEL, newId, toShapes, getLayers, getMachineMode, toolForShape, JOINT_KINDS, RELIEFS };
}

export function openJointDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.joint_gen_open(host(), log, done)));
}
