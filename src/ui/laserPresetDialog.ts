/**
 * FENSTER „MATERIAL-VORLAGEN“ (Laser-Bibliothek → 📋 Vorlagen)
 *
 * Laserart + Watt einstellen, dann pro Material/Dicke/Arbeit mit ＋ eine Ebene mit Startwerten anlegen.
 * Gravur-Ebenen kommen vor die Schneide-Ebenen (Reihenfolge in der Liste = Laser-Reihenfolge).
 * Oben „Meine Vorlagen“: getestete Ebenen merken und wieder einsetzen (ownPresets.ts).
 * Werte und Umrechnung: laserPresets.ts
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { addLayer, getLayers, moveLayer } from "../laserLayers";
import { PRESETS, LaserKind, LaserPreset, presetValues, REF_WATT, LASER_KINDS, LINE_INTERVAL } from "../laserPresets";
import { ownPresetHost } from "./ownPresetSection";
import { fmtFeed } from "../units";
import { ruleSure } from "../ruleCheckRust";

const KEY = "cnc_craft_laser_presets";

const f2 = (v: number) => String(Math.round(v * 100) / 100);

function load(): { kind: LaserKind; watt: number } {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    const kind: LaserKind = LASER_KINDS.includes(s.kind) ? s.kind : "diode";
    const watt = Number(s.watt) > 0 ? Number(s.watt) : REF_WATT[kind];
    return { kind, watt };
  } catch { return { kind: "diode", watt: REF_WATT.diode }; }
}

/** Name der neuen Ebene, z. B. „Pappel-Sperrholz 3 mm schneiden“ */
function presetName(p: LaserPreset): string {
  const mat = t("llib.mat." + p.mat);
  return p.thick > 0 ? t("llib.pre.nameThick", { m: mat, d: f2(p.thick), op: t("llib.pre." + p.op) }) : t("llib.pre.name", { m: mat, op: t("llib.pre." + p.op) });
}

/** Art und Watt aus den Feldern (ungültige Watt → übliche Leistung der Art) */
function readKW(kindText: string, wattText: string): { kind: LaserKind; watt: number } {
  const kind: LaserKind = LASER_KINDS.includes(kindText as LaserKind) ? kindText as LaserKind : "diode";
  const w = parseFloat(wattText);
  return { kind, watt: Number.isFinite(w) && w > 0 ? w : REF_WATT[kind] };
}

/** Zeilen der Liste: passende Vorlagen zuerst; done = schon angelegt (für diese Art + Watt) */
function presetRows(kind: LaserKind, watt: number, added: Set<string>) {
  const sorted = [...PRESETS].sort((a, b) => Number(!a[kind]) - Number(!b[kind]));
  return sorted.map(p => {
    const v = presetValues(p, kind, watt);
    return {
      p, v, done: added.has(p.id + kind + watt),
      vals: v ? `${v.power} % · ${fmtFeed(v.speed)}${v.passes > 1 ? ` · ${v.passes}×` : ""}` : t("llib.pre.unsuited"),
      weak: v?.weak ? t("llib.pre.weak") : "", note: p.note ? t(p.note) : "",
    };
  });
}

/** Ebene aus einer Vorlage anlegen (Gravieren vor Schneiden); false = passt nicht */
function addPreset(p: LaserPreset, kind: LaserKind, watt: number, onAdded: (id: string) => void): boolean {
  // Laserleistung und Tempo: Rust und Fenster rechnen beide, Rusts Werte gelten nur, wenn sie gleich sind (ruleSure)
  const v = ruleSure(["presetValues", p, kind, watt], () => presetValues(p, kind, watt));
  if (!v) return false;
  try { localStorage.setItem(KEY, JSON.stringify({ kind, watt })); } catch { /* egal */ }
  const engrave = p.op === "engrave";
  const l = addLayer({
    name: presetName(p), mode: engrave ? "fill" : "line",
    power: v.power, speed: v.speed, fillPower: v.power, fillSpeed: v.speed, passes: v.passes,
    interval: LINE_INTERVAL[kind], angle: 0, air: !engrave, leadIn: 0,
    material: t("llib.mat." + p.mat), thickness: p.thick,
    notes: t("llib.pre.layerNote", { kind: t("llib.pre.kind." + kind), w: f2(watt) })
  });
  // Gravieren vor Schneiden: nach oben über alle Linien-Ebenen
  if (engrave) {
    for (let guard = 0; guard < 500; guard++) {
      const ls = getLayers(), i = ls.findIndex(x => x.id === l.id);
      if (i <= 0 || ls[i - 1].mode !== "line") break;
      moveLayer(l.id, -1);
    }
  }
  onAdded(l.id);
  return true;
}
const ownLaser = (onAdded: (id: string) => void) => [
  "laser" as const, () => getLayers().map(l => ({ id: l.id, name: l.name, values: l })),
  (d: Record<string, unknown>) => t("own.laserInfo", { p: Number(d.power) || 0, v: Number(d.speed) || 0, n: Number(d.passes) || 1 }),
  (label: string, data: Record<string, unknown>) => { const l = addLayer({ ...data, name: label }); onAdded(l.id); }] as const;

export function openLaserPresetDialog(onAdded: (id: string) => void) {
  const init = load();
  void loadRustUi().then(ui => {
    document.getElementById("lpre-overlay")?.remove();
    const texts = Object.fromEntries([...keysWithPrefix("llib.pre."), ...keysWithPrefix("own.")].map(k => [k, t(k)]));
    const added = new Set<string>();
    ui!.open_laser_presets(JSON.stringify(texts), JSON.stringify({ kind: init.kind, watt: String(init.watt), kinds: LASER_KINDS }), {
      ...ownPresetHost(...ownLaser(onAdded)),
      refWatt: (k: string) => String(REF_WATT[readKW(k, "").kind]),
      rows: (k: string, w: string) => {
        const { kind, watt } = readKW(k, w);
        return JSON.stringify({
          note: kind === "fiber" ? t("llib.pre.fiberNote") : "",
          rows: presetRows(kind, watt, added).map(r => ({ id: r.p.id, cut: r.p.op === "cut", name: presetName(r.p), vals: r.vals, weak: r.weak, note: r.note, off: !r.v || r.done, done: r.done })),
        });
      },
      add: (id: string, k: string, w: string) => {
        const p = PRESETS.find(x => x.id === id);
        const { kind, watt } = readKW(k, w);
        if (!p || !addPreset(p, kind, watt, onAdded)) return false;
        added.add(p.id + kind + watt);
        return true;
      },
    });
  });
}
