/**
 * DEKO-ANHÄNGER (früher Weihnachtsschmuck) – Fenster (Generatoren): Thema (Weihnachten, Ostern, Halloween, Jahreszeiten,
 * Liebe) wählen – es filtert Formen, Verzierungen, Aufsätze und Landschaften –, dann Form wählen, Name (und zweite Zeile) eingeben, Vorschau mit Größe,
 * „Aufs Bett“ legt den Anhänger als Gruppe in die Bettmitte. Die Geometrie entsteht in ornament.ts.
 *
 * Werte laden, Texte, Fenster öffnen, Schrift nachzeichnen und „Aufs Bett“ laufen in Rust (src-ui/gens3.rs), das Fenster in src-ui/orn.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline, translateShape, shapeToPaths } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { SCENE_KINDS } from "../landscape";
import { isTheme } from "./themePicker";
import { selectedShapes } from "./selection";
import { packArea, sizedArea } from "../shapeBox";
import { ORNAMENT_SHAPES, ORNAMENT_DECOS, ORNAMENT_TOPPERS } from "../ornament";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, translateShape, shapeToPaths, toShapes,
    traceTextWithFont, createFontPicker, getLayers, SCENE_KINDS, isTheme, selectedShapes, packArea, sizedArea, ORNAMENT_SHAPES, ORNAMENT_DECOS, ORNAMENT_TOPPERS };
}

export function openOrnamentDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.ornament_gen_open(host(), log, done)));
}
