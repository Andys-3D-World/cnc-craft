/**
 * FENSTER „MATERIAL-VORLAGEN“ FÜR PLASMA (Plasma-Bibliothek → 📋 Material-Vorlagen)
 *
 * Geräteklasse (40 A / 60 A) wählen, dann je Material und Blechdicke mit ＋ einen Schnitt mit Startwerten anlegen.
 * Oben „Meine Vorlagen“: getestete Schnitte merken und wieder einsetzen. Werte: plasmaPresets.ts
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { addCut, getCuts } from "../plasmaCuts";
import { PLASMA_PRESETS, PLASMA_AMPS, PlasmaPreset } from "../plasmaPresets";
import { ownPresetHost } from "./ownPresetSection";

const KEY = "cnc_craft_plasma_presets";

const f2 = (v: number) => String(Math.round(v * 100) / 100);

function presetName(p: PlasmaPreset): string {
  return t("ppre.name", { m: t("plib.mat." + p.mat), d: f2(p.thick), a: p.amps });
}
/** Kurzinfo für Vorlagen (eingebaut und eigene) */
function info(d: Record<string, unknown>): string {
  const n = (k: string) => f2(Number(d[k]) || 0);
  return t("ppre.info", { v: n("speed"), k: n("kerf"), h: n("pierceHeight"), s: n("pierceDelay"), c: n("cutHeight") });
}

/** Schnitt aus einer Vorlage anlegen */
function addPreset(p: PlasmaPreset, onAdded: (id: string) => void) {
  const c = addCut({
    name: presetName(p), speed: p.speed, kerf: p.kerf, pierceHeight: p.pierceHeight, pierceDelay: p.pierceDelay,
    cutHeight: p.cutHeight, leadIn: p.leadIn, material: t("plib.mat." + p.mat), thickness: p.thick, amps: p.amps,
    notes: t("ppre.cutNote")
  });
  onAdded(c.id);
}
const ownPlasma = (onAdded: (id: string) => void) => [
  "plasma" as const, () => getCuts().map(c => ({ id: c.id, name: c.name, values: c })), info,
  (label: string, data: Record<string, unknown>) => { const c = addCut({ ...data, name: label }); onAdded(c.id); }] as const;

export function openPlasmaPresetDialog(onAdded: (id: string) => void) {
  let amps = 40;
  try { const s = JSON.parse(localStorage.getItem(KEY) || "{}"); if (PLASMA_AMPS.includes(s.amps)) amps = s.amps; } catch { /* egal */ }
  void loadRustUi().then(ui => {
    document.getElementById("ppre-overlay")?.remove();
    const texts = Object.fromEntries([...keysWithPrefix("ppre."), ...keysWithPrefix("own."), "llib.pre.close", "llib.pre.add", "llib.pre.added"].map(k => [k, t(k)]));
    ui!.open_plasma_presets(JSON.stringify(texts), JSON.stringify({ amps, list: PLASMA_AMPS }), {
      ...ownPresetHost(...ownPlasma(onAdded)),
      ampsText: (a: number) => t("ppre.ampsOpt", { a }),
      rows: (a: number) => JSON.stringify(PLASMA_PRESETS.filter(p => p.amps === a).map(p => ({ id: p.id, name: presetName(p), info: info(p as unknown as Record<string, unknown>) }))),
      setAmps: (a: number) => { try { localStorage.setItem(KEY, JSON.stringify({ amps: a })); } catch { /* egal */ } },
      add: (id: string) => { const p = PLASMA_PRESETS.find(x => x.id === id); if (p) addPreset(p, onAdded); return !!p; },
    });
  });
}
