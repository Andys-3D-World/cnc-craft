/**
 * VOGELHAUS-GENERATOR – Fenster (wie der Box-Generator): Art wählen (Nistkasten oder Anhänger), Maße eingeben,
 * Vorschau (Platten oder 3D), Platten aufs Bett. Die Geometrie entsteht in birdhouse.ts.
 * Jede Art merkt sich ihre eigenen Werte – beim Umschalten kommen die zuletzt benutzten wieder.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens2.rs), das Fenster in src-ui/bh.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { HOLE_SIZES, HANGERS, ENTRANCES, BASES, ROOF_EDGES } from "../birdhouse";
import { Box3DView } from "./box3d";
import { layout } from "./boxGen";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, createPolyline, HOLE_SIZES, HANGERS, ENTRANCES, BASES,
    ROOF_EDGES, Box3DView, layout };
}

export function openBirdhouseDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.birdhouse_gen_open(host(), log, done)));
}
