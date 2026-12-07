/**
 * LÜFTUNGSGITTER / LOCHMUSTER – Fenster (Generatoren): Form, Muster, Lochgröße, Steg, Rand, Platte und
 * Befestigungslöcher. „Aufs Bett“ legt Löcher und Umriss als eine Gruppe in die Bettmitte (stärkste Linien-Ebene).
 * Geometrie: vent.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens1.rs), das Fenster in src-ui/vent.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { VENT_SHAPES, VENT_PATTERNS } from "../vent";
import { loadRustUi } from "../rustUi";

function host() {
  return { loadSettings, saveSettings, t, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, getLayers, getMachineMode, toolForShape, VENT_SHAPES, VENT_PATTERNS };
}

export function openVentDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.vent_gen_open(host(), log, done)));
}
