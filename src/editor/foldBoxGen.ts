/**
 * FALTSCHACHTEL – Fenster (Generatoren): Bauart, Maße, Karton, Klappen, Verschluss, Fenster/Loch, Faltlinien.
 * Vorschau: rot = schneiden, blau gestrichelt = falten. Geometrie: foldBox.ts.
 *
 * Faltlinien liegen auf einer eigenen Ebene mit wenig Leistung, die vor der Schnitt-Ebene steht. Beim Fräsen werden sie nur
 * flach angeritzt; Plasma schneidet immer durch, dort geht der Generator nicht (plasmaCam lässt auch später Faltlinien weg).
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens2.rs), das Fenster in src-ui/fold.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, matchDefaults, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, createPolyline, newId } from "../shapeTransform";
import { addLayer, ensureLayerBefore, getLayer, getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { FOLD_OUTPUTS, FOLD_STYLES } from "../foldBox";

function host() {
  return { loadSettings, saveSettings, matchDefaults, t, icon, app, bedSizeMm, MM_TO_PIXEL, createPolyline, newId, addLayer, ensureLayerBefore,
    getLayer, getLayers, getMachineMode, FOLD_STYLES, FOLD_OUTPUTS };
}

export function openFoldBoxDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.fold_box_gen_open(host(), log, done)));
}
