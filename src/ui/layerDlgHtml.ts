/**
 * DIALOGE „Laser-Ebene“ und „Plasma-Schnitt“ (neu / bearbeiten) als HTML – ohne Fenster, damit es auch in Tests läuft.
 * Gebaut in Rust (src-wasm/layerdlg.rs, Befehle layer_dlg und cut_dlg); die *Ts-Fassungen sind die bisherigen (vorher
 * direkt in laserLayers.ts / plasmaCuts.ts) und springen ein, wenn Rust nicht antwortet oder ein Wert keine Zahl ist.
 * NUR DAS HTML: Felder lesen, Farbe wählen, Speichern und Löschen bleiben in laserLayers.ts / plasmaCuts.ts.
 * tests/layerDlgRust.test.ts
 */
import { rustNow } from "../wasm/rustNow.ts";
import { escapeAttr } from "../i18n/htmlEsc.ts";

export type Tr = (key: string) => string;
const esc = escapeAttr;

/** colors: LAYER_COLORS, kinds: FILL_KINDS (aus laserLayers.ts) */
export interface LayerDlgIn {
  isNew: boolean; canDelete: boolean; colors: readonly string[]; kinds: readonly string[];
  l: {
    name: string; color: string; mode: string; power: number; speed: number; passes: number; interval: number; angle: number;
    fillKind?: string; fillPower: number; fillSpeed: number; leadIn: number; overcut: number; zStep: number; air?: boolean;
  };
}
export interface CutDlgIn {
  isNew: boolean; canDelete: boolean; colors: readonly string[];
  c: { name: string; color: string; speed: number; kerf: number; pierceHeight: number; pierceDelay: number; cutHeight: number; leadIn: number; leadOut: number };
}

const NUM_L = ["power", "speed", "passes", "interval", "angle", "fillPower", "fillSpeed", "leadIn", "overcut", "zStep"] as const;
const NUM_C = ["speed", "kerf", "pierceHeight", "pierceDelay", "cutHeight", "leadIn", "leadOut"] as const;
const fin = (x: unknown) => typeof x === "number" && Number.isFinite(x);

/** Texte, die die Dialoge brauchen (für Rust) */
function texts(tr: Tr, keys: string[]): Record<string, string> {
  const o: Record<string, string> = {};
  for (const k of keys) o[k] = tr(k);
  return o;
}
const layerKeys = (kinds: readonly string[]) => ["laser.newTitle", "laser.editTitle", "laser.name", "laser.color", "laser.modeLabel", "laser.mode.line", "laser.mode.fill",
  "laser.mode.fill+line", "laser.power", "laser.speed", "laser.passes", "laser.interval", "laser.angle", "laser.fillKindTip", "laser.fillKind",
  ...kinds.map(k => "laser.fillKind." + k), "laser.fillPower", "laser.fillSpeed", "laser.leadIn", "laser.leadInTip", "laser.overcut",
  "laser.overcutTip", "laser.zStep", "laser.zStepTip", "laser.air", "laser.dlgHint", "dlg.cancel", "tool.create", "tool.save"];
const CUT_KEYS = ["plasma.newTitle", "plasma.editTitle", "laser.name", "plasma.namePh", "laser.color", "laser.speed", "plasma.kerf",
  "plasma.pierceHeight", "plasma.pierceDelay", "plasma.cutHeight", "plasma.leadIn", "plasma.leadOut", "plasma.dlgHint", "dlg.cancel",
  "tool.create", "tool.save"];

/** Laser-Ebene: Rust zuerst */
export function layerDlgHtml(tr: Tr, d: LayerDlgIn): string {
  if (NUM_L.every(k => fin(d.l[k])) && typeof d.l.name === "string" && typeof d.l.color === "string" && typeof d.l.mode === "string") {
    try {
      const r = rustNow<{ html: string }>("layer_dlg", { ...d, tx: texts(tr, layerKeys(d.kinds)) });
      if (r && typeof r.html === "string" && r.html.includes('id="ll-ok"')) return r.html;
    } catch { /* bisherige Fassung */ }
  }
  return layerDlgTs(tr, d);
}

/** Plasma-Schnitt: Rust zuerst */
export function cutDlgHtml(tr: Tr, d: CutDlgIn): string {
  if (NUM_C.every(k => fin(d.c[k])) && typeof d.c.name === "string" && typeof d.c.color === "string") {
    try {
      const r = rustNow<{ html: string }>("cut_dlg", { ...d, tx: texts(tr, CUT_KEYS) });
      if (r && typeof r.html === "string" && r.html.includes('id="pc-ok"')) return r.html;
    } catch { /* bisherige Fassung */ }
  }
  return cutDlgTs(tr, d);
}

export function layerDlgTs(tr: Tr, d: LayerDlgIn): string {
  const t = tr, src = d.l, isNew = d.isNew;
  const row = (key: string, id: string, value: number, step: string, unit: string, extra = "") => `
      <label class="dlg-row" ${extra}><span>${t(key)}</span>
        <span class="dlg-num"><input id="${id}" type="number" value="${value}" step="${step}"><em>${unit}</em></span></label>`;
  return `
    <div class="dlg-box" role="dialog">
      <h3>🔦 ${t(isNew ? "laser.newTitle" : "laser.editTitle")}</h3>
      <label class="dlg-row"><span>${t("laser.name")}</span>
        <input id="ll-name" type="text" value="${esc(src.name)}" style="width:180px;"></label>
      <div class="dlg-row"><span>${t("laser.color")}</span>
        <span class="ll-colors">${d.colors.map(c => `<button type="button" class="ll-color${c === src.color ? " active" : ""}" data-color="${c}" style="background:${c}"></button>`).join("")}</span></div>
      <label class="dlg-row"><span>${t("laser.modeLabel")}</span>
        <select id="ll-mode" style="width:150px;">
          <option value="line" ${src.mode === "line" ? "selected" : ""}>${t("laser.mode.line")}</option>
          <option value="fill" ${src.mode === "fill" ? "selected" : ""}>${t("laser.mode.fill")}</option>
          <option value="fill+line" ${src.mode === "fill+line" ? "selected" : ""}>${t("laser.mode.fill+line")}</option>
        </select></label>
      ${row("laser.power", "ll-power", src.power, "1", "%")}
      ${row("laser.speed", "ll-speed", src.speed, "100", "mm/min")}
      ${row("laser.passes", "ll-passes", src.passes, "1", "×")}
      ${row("laser.interval", "ll-interval", src.interval, "0.01", "mm", 'data-fill="1"')}
      ${row("laser.angle", "ll-angle", src.angle, "15", "°", 'data-fill="1"')}
      <label class="dlg-row" data-fill="1" data-tip="${esc(t("laser.fillKindTip"))}"><span>${t("laser.fillKind")}</span>
        <select id="ll-fillkind" style="width:150px;">${d.kinds.map(k => `<option value="${k}" ${src.fillKind === k ? "selected" : ""}>${t("laser.fillKind." + k)}</option>`).join("")}</select></label>
      ${row("laser.fillPower", "ll-fill-power", src.fillPower, "1", "%", 'data-both="1"')}
      ${row("laser.fillSpeed", "ll-fill-speed", src.fillSpeed, "100", "mm/min", 'data-both="1"')}
      ${row("laser.leadIn", "ll-leadin", src.leadIn, "0.5", "mm", `data-line="1" data-tip="${esc(t("laser.leadInTip"))}"`)}
      ${row("laser.overcut", "ll-overcut", src.overcut, "0.5", "mm", `data-line="1" data-tip="${esc(t("laser.overcutTip"))}"`)}
      ${row("laser.zStep", "ll-zstep", src.zStep, "0.1", "mm", `data-line="1" data-tip="${esc(t("laser.zStepTip"))}"`)}
      <label class="dlg-row"><span>${t("laser.air")}</span><input id="ll-air" type="checkbox" ${src.air ? "checked" : ""} style="width:auto;"></label>
      <div class="dlg-hint">${t("laser.dlgHint")}</div>
      <div class="dlg-buttons">
        ${d.canDelete ? `<button id="ll-del" class="btn-secondary dlg-danger">🗑</button>` : ""}
        <button id="ll-cancel" class="btn-secondary" style="flex:1;">${t("dlg.cancel")}</button>
        <button id="ll-ok" class="btn-primary" style="flex:2;">✔ ${t(isNew ? "tool.create" : "tool.save")}</button>
      </div>
    </div>`;
}

export function cutDlgTs(tr: Tr, d: CutDlgIn): string {
  const t = tr, src = d.c, isNew = d.isNew;
  const row = (key: string, id: string, value: number, step: string, unit: string) => `
      <label class="dlg-row"><span>${t(key)}</span>
        <span class="dlg-num"><input id="${id}" type="number" value="${value}" min="0" step="${step}"><em>${unit}</em></span></label>`;
  return `
    <div class="dlg-box" role="dialog">
      <h3>🔥 ${t(isNew ? "plasma.newTitle" : "plasma.editTitle")}</h3>
      <label class="dlg-row"><span>${t("laser.name")}</span>
        <input id="pc-name" type="text" value="${esc(src.name)}" placeholder="${esc(t("plasma.namePh"))}" style="width:180px;"></label>
      <div class="dlg-row"><span>${t("laser.color")}</span>
        <span class="ll-colors">${d.colors.map(c => `<button type="button" class="ll-color${c === src.color ? " active" : ""}" data-color="${c}" style="background:${c}"></button>`).join("")}</span></div>
      ${row("laser.speed", "pc-speed", src.speed, "100", "mm/min")}
      ${row("plasma.kerf", "pc-kerf", src.kerf, "0.1", "mm")}
      ${row("plasma.pierceHeight", "pc-ph", src.pierceHeight, "0.1", "mm")}
      ${row("plasma.pierceDelay", "pc-pd", src.pierceDelay, "0.1", "s")}
      ${row("plasma.cutHeight", "pc-ch", src.cutHeight, "0.1", "mm")}
      ${row("plasma.leadIn", "pc-lead", src.leadIn, "0.5", "mm")}
      ${row("plasma.leadOut", "pc-leadout", src.leadOut, "0.5", "mm")}
      <div class="dlg-hint">${t("plasma.dlgHint")}</div>
      <div class="dlg-buttons">
        ${d.canDelete ? `<button id="pc-del" class="btn-secondary dlg-danger">🗑</button>` : ""}
        <button id="pc-cancel" class="btn-secondary" style="flex:1;">${t("dlg.cancel")}</button>
        <button id="pc-ok" class="btn-primary" style="flex:2;">✔ ${t(isNew ? "tool.create" : "tool.save")}</button>
      </div>
    </div>`;
}
