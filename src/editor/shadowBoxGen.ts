/**
 * SCHATTENBOX / LICHTBOGEN – Fenster (Generatoren): Umriss, Größe, Anzahl Schichten, Landschaft (🎲 neu würfeln),
 * Sterne/Mond, Schleife, Standfuß mit Schlitzen, Text (vorn stehend oder hinten graviert, mit Schriftwahl).
 * Vorschau zeigt alle Schichten übereinander wie fertig gebaut.
 * „Aufs Bett“ legt alle Teile nebeneinander (jedes eine Gruppe). Geometrie: shadowBox.ts.
 *
 * Werte laden, Texte, Fenster öffnen, Schrift nachzeichnen und „Aufs Bett“ laufen in Rust (src-ui/gens4.rs), das Fenster in src-ui/sb.rs.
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
import { SCENE_KINDS } from "../landscape";
import { isTheme } from "./themePicker";
import { BOX_SHAPES } from "../shadowBox";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, toShapes, getLayers, traceTextWithFont, createFontPicker,
    SCENE_KINDS, isTheme, BOX_SHAPES };
}

export function openShadowBoxDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.shadow_box_gen_open(host(), log, done)));
}
