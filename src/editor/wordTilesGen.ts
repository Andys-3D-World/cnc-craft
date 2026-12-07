/**
 * WORTPLÄTTCHEN-ANHÄNGER – Fenster (Generatoren): Namen eingeben, Familienname und Jahr für den Fuß, Form und Größe,
 * Plättchen einzeln (zum Aufkleben, mit Hilfslinien) oder direkt graviert. „Aufs Bett“ legt Grundplatte, Rahmen und
 * Plättchen nebeneinander. Die Geometrie entsteht in wordTiles.ts.
 *
 * Werte laden, Texte, Fenster öffnen, Schrift nachzeichnen und „Aufs Bett“ laufen in Rust (src-ui/gens4.rs), das Fenster in src-ui/wt.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import { tileOutline } from "../wordTiles";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, toShapes, getLayers, traceTextWithFont, createFontPicker, tileOutline };
}

export function openWordTilesDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.word_tiles_gen_open(host(), log, done)));
}
