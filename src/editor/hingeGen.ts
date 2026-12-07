/**
 * FLEX-SCHARNIER – Fenster (Generatoren): Muster, Platte, Scharnier-Zone, Abstand/Schnitt/Steg, Vorschlag aus der
 * Materialdicke. „Aufs Bett“ legt Platte und Schnitte als eine Gruppe in die Bettmitte. Geometrie: nur Rust (generators.rs).
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens1.rs), das Fenster in src-ui/hinge.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { HINGE_PATTERNS } from "../livingHinge";
import { loadRustUi } from "../rustUi";

function host() {
  return { loadSettings, saveSettings, t, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, getLayers, getMachineMode, toolForShape, HINGE_PATTERNS };
}

export function openHingeDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.hinge_gen_open(host(), log, done)));
}
