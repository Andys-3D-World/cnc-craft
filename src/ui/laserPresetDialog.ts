/**
 * FENSTER „MATERIAL-VORLAGEN“ (Laser-Bibliothek → 📋 Vorlagen)
 *
 * Laserart + Watt einstellen, dann pro Material/Dicke/Arbeit mit ＋ eine Ebene mit Startwerten anlegen; oben „Meine
 * Vorlagen“. Ablauf: src-ui/presetsh.rs, Fenster: src-ui/presets.rs. Werte und Umrechnung bleiben in laserPresets.ts.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { addLayer, getLayers, moveLayer } from "../laserLayers";
import { PRESETS, presetValues, REF_WATT, LASER_KINDS, LINE_INTERVAL } from "../laserPresets";
import { ownPresets, addOwnPreset, removeOwnPreset } from "../ownPresets";
import { fmtFeed } from "../units";
import { ruleSure } from "../ruleCheckRust";

function host() {
  return { t, keysWithPrefix, LASER_KINDS, REF_WATT, LINE_INTERVAL, PRESETS, presetValues, fmtFeed, ruleSure, addLayer, getLayers, moveLayer,
    ownPresets, addOwnPreset, removeOwnPreset };
}

export function openLaserPresetDialog(onAdded: (id: string) => void) {
  void loadRustUi().then(ui => ui?.laser_presets_open(host(), onAdded));
}
