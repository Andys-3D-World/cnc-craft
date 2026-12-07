/**
 * FAMILIEN-DEKO – Fenster (Generatoren): Familienname, Namen (einer je Zeile), Art, Motiv, Größe, Schrift.
 * Vorschau wie fertig aufgehängt. „Aufs Bett“ legt die Teile so ab (jedes eine Gruppe). Geometrie: familyDeco.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens2.rs), das Fenster in src-ui/fam.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, matchDefaults, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, createPolyline, newId } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { createFontPicker } from "./fontPicker";
import { traceTextWithFont } from "./textTool";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { FAMILY_BARS, FAMILY_INNERS, FAMILY_LAYOUTS, FAMILY_MOTIFS } from "../familyDeco";

function host() {
  return { loadSettings, saveSettings, matchDefaults, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, createPolyline, newId, toShapes,
    createFontPicker, getLayers, traceTextWithFont, FAMILY_LAYOUTS, FAMILY_MOTIFS, FAMILY_BARS, FAMILY_INNERS };
}

export function openFamilyDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.family_gen_open(host(), log, done)));
}
