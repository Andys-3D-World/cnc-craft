/**
 * BOX-GENERATOR – Fenster: Maße eingeben, Vorschau, Platten aufs Bett legen. Die Geometrie entsteht in box.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens3.rs), das Fenster in src-ui/boxw.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { BOX_TYPES } from "../box";
import { Box3DView } from "./box3d";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, createPolyline, BOX_TYPES, Box3DView };
}

export function openBoxDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.box_gen_open(host(), log, done)));
}
