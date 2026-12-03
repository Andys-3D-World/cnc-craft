/**
 * FENSTER „MATERIAL-VORLAGEN“ (Laser-Bibliothek → 📋 Vorlagen)
 *
 * Laserart + Watt einstellen, dann pro Material/Dicke/Arbeit mit ＋ eine Ebene mit Startwerten anlegen.
 * Gravur-Ebenen kommen vor die Schneide-Ebenen (Reihenfolge in der Liste = Laser-Reihenfolge).
 * Oben „Meine Vorlagen“: getestete Ebenen merken und wieder einsetzen (ownPresets.ts).
 * Werte und Umrechnung: laserPresets.ts
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";
import { addLayer, getLayers, moveLayer } from "../laserLayers";
import { PRESETS, LaserKind, LaserPreset, presetValues, REF_WATT, LASER_KINDS, LINE_INTERVAL } from "../laserPresets";
import { mountOwnPresets, ownPresetHost } from "./ownPresetSection";
import { fmtFeed } from "../units";
import { ruleSure } from "../ruleCheckRust";

const KEY = "cnc_craft_laser_presets";

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}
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
  if (options.rust2d) {
    void loadRustUi().then(ui => {
      if (!ui?.open_laser_presets) { openLaserTs(init, onAdded); return; }
      document.getElementById("lpre-overlay")?.remove();
      const texts = Object.fromEntries([...keysWithPrefix("llib.pre."), ...keysWithPrefix("own.")].map(k => [k, t(k)]));
      const added = new Set<string>();
      ui.open_laser_presets(JSON.stringify(texts), JSON.stringify({ kind: init.kind, watt: String(init.watt), kinds: LASER_KINDS }), {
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
    return;
  }
  openLaserTs(init, onAdded);
}

function openLaserTs(init: { kind: LaserKind; watt: number }, onAdded: (id: string) => void) {
  document.getElementById("lpre-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "lpre-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:640px;">
      <h3>📋 ${esc(t("llib.pre.title"))}</h3>
      <div class="dlg-hint">${esc(t("llib.pre.desc"))}</div>
      <div class="own-box" id="lpre-own"></div>
      <div style="display:flex;gap:12px;flex-wrap:wrap;margin:6px 0;">
        <label class="dlg-row" style="flex:1;min-width:200px;"><span>${esc(t("llib.pre.kind"))}</span>
          <select id="lpre-kind" class="prop-input" style="width:auto;">
            ${LASER_KINDS.map(k => `<option value="${k}"${init.kind === k ? " selected" : ""}>${esc(t("llib.pre.kind." + k))}</option>`).join("")}
          </select></label>
        <label class="dlg-row" style="flex:1;min-width:200px;" data-tip="${esc(t("llib.pre.wattTip"))}"><span>${esc(t("llib.pre.watt"))}</span>
          <span class="dlg-num"><input id="lpre-watt" type="number" min="1" step="1" value="${init.watt}"><em>W</em></span></label>
      </div>
      <div id="lpre-kindnote" class="dlg-hint" style="color:var(--color-warning);"></div>
      <div id="lpre-list" style="max-height:340px;overflow:auto;border:1px solid rgba(255,255,255,0.08);border-radius:8px;"></div>
      <div class="dlg-hint">⚠️ ${esc(t("llib.pre.hint"))}</div>
      <div class="dlg-buttons">
        <button id="lpre-close" class="btn-primary">${esc(t("llib.pre.close"))}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const kindSel = ov.querySelector("#lpre-kind") as HTMLSelectElement;
  const wattIn = ov.querySelector("#lpre-watt") as HTMLInputElement;
  const list = ov.querySelector("#lpre-list") as HTMLElement;
  const added = new Set<string>();

  const read = () => readKW(kindSel.value, wattIn.value);

  const render = () => {
    const { kind, watt } = read();
    // Faserlaser: nur Geräte, die CNC Craft über GRBL ansteuert – Hinweis zeigen
    (ov.querySelector("#lpre-kindnote") as HTMLElement).textContent = kind === "fiber" ? t("llib.pre.fiberNote") : "";
    list.innerHTML = presetRows(kind, watt, added).map(({ p, v, done, vals, weak, note }) => `
        <div class="lpre-row" style="display:flex;align-items:center;gap:10px;padding:6px 10px;border-bottom:1px solid rgba(255,255,255,0.05);">
          <span style="width:22px;text-align:center;">${p.op === "cut" ? "✂️" : "▦"}</span>
          <div style="flex:1;min-width:0;">
            <div><b>${esc(presetName(p))}</b></div>
            <div class="tool-scope">${v ? vals : esc(vals)}${weak ? ` <span style="color:var(--color-warning);">${esc(weak)}</span>` : ""}</div>${note ? `<div class="tool-scope">${esc(note)}</div>` : ""}
          </div>
          <button type="button" class="btn-secondary btn-compact" data-id="${p.id}" ${!v || done ? "disabled" : ""}>${done ? "✔ " + esc(t("llib.pre.added")) : "＋ " + esc(t("llib.pre.add"))}</button>
        </div>`).join("");
  };

  list.addEventListener("click", e => {
    const b = (e.target as HTMLElement).closest("button[data-id]") as HTMLButtonElement | null;
    if (!b || b.disabled) return;
    const p = PRESETS.find(x => x.id === b.dataset.id);
    if (!p) return;
    const { kind, watt } = read();
    if (!addPreset(p, kind, watt, onAdded)) return;
    added.add(p.id + kind + watt);
    render();
  });
  kindSel.addEventListener("change", () => {
    // beim Wechsel der Laserart die übliche Leistung vorschlagen
    wattIn.value = String(REF_WATT[read().kind]);
    render();
  });
  wattIn.addEventListener("input", render);
  mountOwnPresets(ov.querySelector("#lpre-own") as HTMLElement, ...ownLaser(onAdded));
  const close = () => ov.remove();
  ov.querySelector("#lpre-close")!.addEventListener("click", close);
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  render();
}
