/**
 * LINEAL / WINKELMESSER / ZIFFERBLATT – Fenster (Generatoren). Vorschau mit Strichen und Zahlen; „Aufs Bett“ setzt die
 * Zahlen in Einzellinien-Schrift (schnell zu gravieren) und legt alles als Gruppe in die Bettmitte:
 * Umriss + Löcher auf der stärksten Linien-Ebene (schneiden), Striche + Zahlen auf der schwächsten (gravieren).
 * Geometrie: scales.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens1.rs), das Fenster in src-ui/scale.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { traceSingleLine } from "./singleLine";
import { getLayers } from "../laserLayers";
import { t } from "../i18n/i18n";
import { SCALE_KINDS, NUMERALS } from "../scales";
import { loadRustUi } from "../rustUi";

function host() {
  return { loadSettings, saveSettings, t, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, traceSingleLine, getLayers, SCALE_KINDS, NUMERALS };
}

export function openScaleDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.scale_gen_open(host(), log, done)));
}
