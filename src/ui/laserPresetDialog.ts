/**
 * FENSTER „MATERIAL-VORLAGEN“ (Laser-Bibliothek → 📋 Vorlagen)
 *
 * Laserart + Watt einstellen, dann pro Material/Dicke/Arbeit mit ＋ eine Ebene mit Startwerten anlegen; oben „Meine
 * Vorlagen“. Ablauf: src-ui/presetsh.rs, Fenster: src-ui/presets.rs. Die Liste steht in laserPresets.ts, die Umrechnung auf den
 * eigenen Laser rechnet nur Rust (rules.rs, presetValues; ohne brauchbare Antwort: „passt nicht“).
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { addLayer, getLayers, moveLayer } from "../laserLayers";
import { laserPresets, refWatt, LASER_KINDS, lineInterval, type LaserKind, type LaserPreset, type PresetValues } from "../laserPresets";
import { ownPresets, addOwnPreset, removeOwnPreset } from "../ownPresets";
import { fmtFeed } from "../units";
import { ruleNow } from "../ruleCheckRust";

const fine = (v: any) => v === null || (!!v && typeof v === "object" && [v.power, v.speed, v.passes].every(Number.isFinite) && typeof v.weak === "boolean");
/** Startwerte für den eigenen Laser – nur Rust; null = Laserart passt nicht (oder keine Antwort) */
const presetValues = (p: LaserPreset, kind: LaserKind, watt: number) => ruleNow<PresetValues | null>(["presetValues", p, kind, watt], null, fine);

function host() {
  return { t, keysWithPrefix, LASER_KINDS, REF_WATT: refWatt(), LINE_INTERVAL: lineInterval(), PRESETS: laserPresets(), presetValues, fmtFeed, addLayer, getLayers, moveLayer,
    ownPresets, addOwnPreset, removeOwnPreset };
}

export function openLaserPresetDialog(onAdded: (id: string) => void) {
  void loadRustUi().then(ui => ui?.laser_presets_open(host(), onAdded));
}
