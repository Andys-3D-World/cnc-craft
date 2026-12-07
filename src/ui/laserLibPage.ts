/**
 * REITER "LASER-BIBLIOTHEK" (im Laser-Modus anstelle der Fräswerkzeuge)
 *
 * Links die Liste der Laser-Ebenen (★ = Standard-Ebene) mit den Laser-Einstellungen, rechts der Editor mit Vorschau.
 * Ablauf und Bild: src-ui/llibh.rs, gezeichnet in src-ui/laserlib.rs. Die Daten liegen in laserLayers.ts – dieselben
 * Ebenen wie rechts im CAM-Bereich.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { formatScanText, parseScanText } from "../scanOffset";
import {
  LAYER_COLORS, LAYERS_CHANGED, getLayers, getLayer, addLayer, updateLayer, removeLayer,
  duplicateLayer, moveLayer, activeLayer, setActiveLayer, layerInfo, laserSettings, setLaserSettings, FILL_KINDS
} from "../laserLayers";
import { openLaserPresetDialog } from "./laserPresetDialog";
import { fmtLenShort, unitName } from "../units";

function host() {
  return { t, keysWithPrefix, LAYERS_CHANGED, getLayers, getLayer, addLayer, updateLayer, removeLayer, duplicateLayer, moveLayer,
    activeLayer: () => activeLayer, setActiveLayer, layerInfo, laserSettings, setLaserSettings, FILL_KINDS, LAYER_COLORS, openLaserPresetDialog,
    fmtLenShort, unitName, formatScanText, parseScanText };
}

export function initLaserLibPage() {
  void loadRustUi().then(ui => ui?.laser_page_init(host()));
}

/** Sprache gewechselt: komplett neu aufbauen */
export function rebuildLaserLibPage() {
  void loadRustUi().then(ui => ui?.laser_page_rebuild(host()));
}
