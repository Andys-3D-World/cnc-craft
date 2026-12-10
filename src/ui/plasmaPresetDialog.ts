/**
 * FENSTER „MATERIAL-VORLAGEN“ FÜR PLASMA (Plasma-Bibliothek → 📋 Material-Vorlagen)
 *
 * Geräteklasse (40 A / 60 A) wählen, dann je Material und Blechdicke mit ＋ einen Schnitt mit Startwerten anlegen; oben
 * „Meine Vorlagen“. Ablauf: src-ui/presetsh.rs, Fenster: src-ui/presets.rs. Die Werte stehen in Rust (src-wasm/plasmapresets.rs).
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { addCut, getCuts } from "../plasmaCuts";
import { plasmaPresets, plasmaAmps } from "../plasmaPresets";
import { ownPresets, addOwnPreset, removeOwnPreset } from "../ownPresets";

function host() {
  return { t, keysWithPrefix, PLASMA_PRESETS: plasmaPresets(), PLASMA_AMPS: plasmaAmps(), addCut, getCuts, ownPresets, addOwnPreset, removeOwnPreset };
}

export function openPlasmaPresetDialog(onAdded: (id: string) => void) {
  void loadRustUi().then(ui => ui?.plasma_presets_open(host(), onAdded));
}
