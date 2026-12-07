/**
 * 3D-STECKANHÄNGER – Fenster (Generatoren): Form, Größe, Materialstärke (Schlitz), Verzierung, Zierlinie.
 * Vorschau beider Teile; „Aufs Bett“ legt sie nebeneinander (jedes eine Gruppe). Geometrie: slotOrnament.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens4.rs), das Fenster in src-ui/slot.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { ORNAMENT_DECOS } from "../ornament";
import { isTheme } from "./themePicker";
import { SLOT_SHAPES } from "../slotOrnament";
import { THEMES } from "../themes";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, toShapes, getLayers,
    ORNAMENT_DECOS, isTheme, SLOT_SHAPES, THEMES };
}

export function openSlotOrnamentDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.slot_ornament_gen_open(host(), log, done)));
}
