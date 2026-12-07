/**
 * REITER "PLASMA-BIBLIOTHEK" (im Plasma-Modus anstelle der Fräswerkzeuge)
 *
 * Links die Liste der Plasma-Schnitte (★ = Standard-Schnitt), rechts der Editor mit Seitenansicht. Ablauf und Bild:
 * src-ui/plibh.rs, gezeichnet in src-ui/plasmalib.rs. Die Daten liegen in plasmaCuts.ts – dieselben Schnitte wie rechts im CAM-Bereich.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import {
  PLASMA_CHANGED, getCuts, getCut, addCut, updateCut, removeCut, duplicateCut, moveCut,
  activeCut, setActiveCut, cutInfo, plasmaSettings, setPlasmaSettings
} from "../plasmaCuts";
import { LAYER_COLORS } from "../laserLayers";
import { openPlasmaPresetDialog } from "./plasmaPresetDialog";
import { fmtLenShort, unitName } from "../units";

function host() {
  return { t, keysWithPrefix, PLASMA_CHANGED, getCuts, getCut, addCut, updateCut, removeCut, duplicateCut, moveCut, activeCut: () => activeCut,
    setActiveCut, cutInfo, plasmaSettings, setPlasmaSettings, LAYER_COLORS, openPlasmaPresetDialog, fmtLenShort, unitName };
}

export function initPlasmaLibPage() {
  void loadRustUi().then(ui => ui?.plasma_page_init(host()));
}

export function rebuildPlasmaLibPage() {
  void loadRustUi().then(ui => ui?.plasma_page_rebuild(host()));
}
