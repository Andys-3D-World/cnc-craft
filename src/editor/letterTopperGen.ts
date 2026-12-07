/**
 * BUCHSTABEN-STECKER-GENERATOR – Fenster (Extras): Zeichen eingeben (jedes Zeichen ein Stecker oder alles auf einem),
 * Rahmen, Rand und Halterung wählen, Vorschau aller Stecker, „Aufs Bett“ legt sie in Reihen aufs Bett (jeder eine Gruppe).
 * Die Geometrie entsteht in letterTopper.ts.
 *
 * Werte laden, Texte, Fenster öffnen, Schrift nachzeichnen und „Aufs Bett“ laufen in Rust (src-ui/gens4.rs), das Fenster in src-ui/lt.rs.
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
import { TOPPER_SHAPES, TOPPER_EDGES, TOPPER_MOUNTS } from "../letterTopper";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, toShapes, getLayers, traceTextWithFont, createFontPicker,
    TOPPER_SHAPES, TOPPER_EDGES, TOPPER_MOUNTS };
}

export function openLetterTopperDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.letter_topper_gen_open(host(), log, done)));
}
