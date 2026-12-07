/**
 * FORMBOX – Fenster (Generatoren): Form wählen (Grundform, Saison, Buchstabe/Ziffer, eigene Form aus der Auswahl), Größe, Höhe, Wandart.
 * Vorschau 2D (alle Teile) und 3D (fertige Kiste). „Aufs Bett“ wie beim Box-Generator. Geometrie und Prüfungen: shapeBox.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens3.rs), das Fenster in src-ui/fbx.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, matchDefaults, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { selectedShapes } from "./selection";
import { MM_TO_PIXEL, createPolyline, shapeToPaths } from "../shapeTransform";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import { getMachineMode } from "../machineMode";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { Box3DView } from "./box3d";
import { sizedArea, packArea, SHAPE_KINDS, WALL_KINDS } from "../shapeBox";

function host() {
  return { loadSettings, saveSettings, matchDefaults, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, createPolyline, selectedShapes, shapeToPaths,
    traceTextWithFont, createFontPicker, getMachineMode, Box3DView, sizedArea, packArea, SHAPE_KINDS, WALL_KINDS };
}

export function openShapeBoxDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.shape_box_gen_open(host(), log, done)));
}
