/**
 * PUZZLE-GENERATOR – Fenster (Generatoren): Größe, Form, Spalten × Reihen, Nasengröße, Unregelmäßigkeit, 🎲 neues Muster.
 * Bild: direkt im Fenster laden (kommt mit aufs Bett, Größe nach dem Bild) oder vorher auswählen – das Puzzle legt sich
 * genau darüber; sonst in die Bettmitte. „Nur im Puzzle gravieren“ setzt den Umriss als Bildmaske (wie Bild → Maske).
 * Die Linien kommen auf die stärkste Linien-Ebene (Schnitt), das Bild auf die Gravier-Ebene. Geometrie: puzzle.ts.
 *
 * Werte laden, Texte, Fenster öffnen, Bild laden und „Aufs Bett“ laufen in Rust (src-ui/gens5.rs), das Fenster in src-ui/pz.rs.
 */
import { icon } from "../ui/icons";
import { editImages, forgetSettings, loadSettings, saveSettings, editContext, genRefresh } from "./genRun";
import { openEngraveDialog } from "../raster/engraveDialog";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { selectedShapes, selectionBounds } from "./selection";
import { getLayers } from "../laserLayers";
import { createImageShape, toImageUV } from "../raster/imageShape";
import { t } from "../i18n/i18n";
import { PUZZLE_SHAPES } from "../puzzle";
import { loadRustUi } from "../rustUi";

function host() {
  return { loadSettings, saveSettings, forgetSettings, editImages, genRefresh, openEngraveDialog, t, icon, app, bedSizeMm, createPolyline, MM_TO_PIXEL, getLayers,
    createImageShape, toImageUV, PUZZLE_SHAPES };
}

export function openPuzzleDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  // die Auswahl jetzt lesen: beim Bearbeiten ist sie nur während des Öffnens leer (sonst wären die alten Teile „die Auswahl“)
  const sb = selectionBounds(), shapes = selectedShapes();
  void loadRustUi().then(ui => inEdit(() => ui!.puzzle_gen_open(host(), sb, shapes, log, done)));
}
