/**
 * PRALINEN-HALTER – Fenster (Generatoren): Thema und Form wie beim Deko-Anhänger, Größe, Materialstärke, Füllung (rund oder Riegel),
 * Tiefe, Spiel, Anzahl Öffnungen, Haltesteg, Aufhänger, Text. Vorschau: alle Schichten nebeneinander.
 * „Aufs Bett“ legt die Teile in einer Reihe ab (jedes eine Gruppe). Geometrie und Prüfungen: candyHolder.ts.
 *
 * Werte laden, Texte, Fenster öffnen, Schrift nachzeichnen und „Aufs Bett“ laufen in Rust (src-ui/gens4.rs), das Fenster in src-ui/ch.rs.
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
import { getMachineMode } from "../machineMode";
import { candySettings } from "../candyHolder";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, toShapes, getLayers, traceTextWithFont, createFontPicker,
    getMachineMode, candySettings };
}

export function openCandyHolderDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.candy_holder_gen_open(host(), log, done)));
}
