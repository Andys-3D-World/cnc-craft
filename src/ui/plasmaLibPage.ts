/**
 * REITER "PLASMA-BIBLIOTHEK" (im Plasma-Modus anstelle der Fräswerkzeuge)
 *
 * Aufbau wie die Werkzeug-Bibliothek der Fräse:
 *   links  – Liste der Plasma-Schnitte (Farbe, Name, Kurzinfo, ★ = Standard-Schnitt),
 *            ＋ neu, ⧉ kopieren, ▲▼ Reihenfolge, wichtigste Maschinen-Einstellungen
 *   rechts – Editor mit Seitenansicht (Einstechhöhe, Schneidhöhe, Anfahrt, Schnittspalt),
 *            Material, Blechdicke, Stromstärke, Geschwindigkeit, Höhen, Notiz
 * Die Daten liegen in plasmaCuts.ts – dieselben Schnitte wie rechts im CAM-Bereich.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import {
  PlasmaCut, PLASMA_CHANGED, getCuts, getCut, addCut, updateCut, removeCut, duplicateCut, moveCut,
  activeCut, setActiveCut, cutInfo, plasmaSettings, setPlasmaSettings
} from "../plasmaCuts";
import { LAYER_COLORS } from "../laserLayers";
import { openPlasmaPresetDialog } from "./plasmaPresetDialog";
import { fmtLenShort, unitName } from "../units";

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}
const f2 = (v: number) => String(Math.round(v * 100) / 100);

const MAT_SUGGEST = ["mild", "stainless", "alu", "galv", "copper", "brass"];

// ---------------------------------------------------------------------
// Seitenansicht: Brenner beim Einstechen und beim Schneiden
// ---------------------------------------------------------------------

export function plasmaPreviewSvg(c: Pick<PlasmaCut, "color" | "pierceHeight" | "cutHeight" | "pierceDelay" | "leadIn" | "kerf" | "thickness">, labels = true): string {
  const W = 260, H = 210;
  const plateTop = 150;
  const plateH = Math.max(6, Math.min(26, (c.thickness || 3) * 3));
  const sc = 9; // px je mm Höhe (begrenzt)
  const ph = Math.min(60, Math.max(4, c.pierceHeight * sc));
  const ch = Math.min(60, Math.max(3, c.cutHeight * sc));
  const xP = 70, xC = 190;
  const kerf = Math.max(3, Math.min(18, c.kerf * 5));
  const torch = (x: number, gap: number, dashed: boolean) => {
    const y = plateTop - gap;
    return `<g ${dashed ? 'opacity="0.55"' : ""}>
      <path d="M${x - 15} ${y - 62} h30 v40 l-8 16 h-14 l-8 -16 z" fill="#3a3a48" stroke="#8a8aa0" stroke-width="1.2" ${dashed ? 'stroke-dasharray="3 2"' : ""}/>
      <rect x="${x - 4}" y="${y - 7}" width="8" height="7" fill="#b07a3a"/>
    </g>`;
  };
  const dim = (x: number, y1: number, y2: number, text: string, left: boolean) => {
    const tx = left ? x - 26 : x + 26;
    return `<g class="plp-dim">
      <line x1="${x}" y1="${y1}" x2="${x}" y2="${y2}"/>
      <path d="M${x - 3} ${y1 + 5} L${x} ${y1} L${x + 3} ${y1 + 5} M${x - 3} ${y2 - 5} L${x} ${y2} L${x + 3} ${y2 - 5}"/>
      ${labels ? `<text x="${tx}" y="${(y1 + y2) / 2 + 4}" text-anchor="middle">${text}</text>` : ""}
    </g>`;
  };
  return `<svg class="plp-svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" xmlns="http://www.w3.org/2000/svg">
    <rect x="1" y="1" width="${W - 2}" height="${H - 2}" rx="12" fill="#121218" stroke="rgba(255,255,255,0.08)"/>
    <!-- Blech mit Schnittspalt unter dem Brenner -->
    <rect x="14" y="${plateTop}" width="${xC - kerf / 2 - 14}" height="${plateH}" fill="#6d727c"/>
    <rect x="${xC + kerf / 2}" y="${plateTop}" width="${W - 14 - xC - kerf / 2}" height="${plateH}" fill="#6d727c"/>
    <!-- Anfahrt -->
    <path d="M${xP} ${plateTop - 3} H${xC - 8}" stroke="${c.color}" stroke-width="2" stroke-dasharray="5 3" fill="none"/>
    <path d="M${xC - 14} ${plateTop - 7} L${xC - 6} ${plateTop - 3} L${xC - 14} ${plateTop + 1}" fill="none" stroke="${c.color}" stroke-width="2"/>
    ${torch(xP, ph, true)}
    ${torch(xC, ch, false)}
    <!-- Lichtbogen -->
    <path d="M${xC} ${plateTop - ch} L${xC - 2} ${plateTop - ch * 0.6} L${xC + 2} ${plateTop - ch * 0.35} L${xC} ${plateTop + plateH}" stroke="#7fd8ff" stroke-width="2.4" fill="none"/>
    ${dim(xP - 28, plateTop - ph, plateTop, f2(c.pierceHeight), true)}
    ${dim(xC + 28, plateTop - ch, plateTop, f2(c.cutHeight), false)}
    ${labels ? `
    <g class="plp-lbl">
      <text x="${xP}" y="22" text-anchor="middle">${esc(t("plib.pv.pierce"))}</text>
      <text x="${xP}" y="36" text-anchor="middle" class="plp-sub">${f2(c.pierceDelay)} s</text>
      <text x="${xC}" y="22" text-anchor="middle">${esc(t("plib.pv.cut"))}</text>
      <text x="${(xP + xC) / 2}" y="${plateTop + plateH + 20}" text-anchor="middle" class="plp-sub">${esc(t("plib.pv.lead", { v: f2(c.leadIn) }))}</text>
      <text x="${xC}" y="${plateTop + plateH + 20}" text-anchor="start" dx="${kerf / 2 + 6}" class="plp-sub">${esc(t("plib.pv.kerf", { v: f2(c.kerf) }))}</text>
    </g>` : ""}
  </svg>`;
}

function infoLine(c: PlasmaCut): string {
  const mat = [c.thickness > 0 ? `${fmtLenShort(c.thickness, 2)} ${unitName()}` : "", c.material, c.amps > 0 ? `${f2(c.amps)} A` : ""].filter(Boolean).join(" ");
  return (mat ? mat + " · " : "") + cutInfo(c);
}

// ---------------------------------------------------------------------
// Seite
// ---------------------------------------------------------------------

let sel: string | null = null;
let isNew = false;
/** Gerüst schon gezeichnet? ("" = neu aufbauen) */
let skel: "" | "rust" = "";

export function initPlasmaLibPage() {
  window.addEventListener(PLASMA_CHANGED, () => renderPlasmaLibPage(false));
  renderPlasmaLibPage();
}

export function rebuildPlasmaLibPage() {
  const page = document.getElementById("plasma-lib-page");
  if (page) page.innerHTML = "";
  skel = "";
  renderPlasmaLibPage();
}

export function renderPlasmaLibPage(withEditor = true) {
  const page = document.getElementById("plasma-lib-page");
  if (!page) return;
  const cuts = getCuts();
  if (!isNew && (!sel || !getCut(sel))) sel = activeCut?.id || cuts[0]?.id || null;
  // Stand jetzt festhalten, gezeichnet wird nach dem Laden (src-ui/plasmalib.rs)
  const st = JSON.stringify(rustState()), ed = withEditor ? JSON.stringify(rustEditor()) : null;
  void loadRustUi().then(ui => {
    if (skel !== "rust" || !page.querySelector(".tlp")) { ui!.mount_plasma_lib(page, JSON.stringify(rustTexts()), rustHost()); skel = "rust"; }
    ui!.plasma_lib_state(st);
    if (ed) ui!.plasma_lib_editor(ed);
  });
}

const rustTexts = () => Object.fromEntries([...keysWithPrefix("plib."), ...keysWithPrefix("plasma."), "llib.pre.button", "ppre.tip", "laser.name", "laser.color",
  "llib.matName", "laser.speed", "tl.notes", "dlg.cancel", "tool.save", "tool.create"].map(k => [k, t(k)]));
function rustState() {
  const cuts = getCuts();
  return {
    items: cuts.map(c => ({ id: c.id, color: c.color, name: c.name, info: infoLine(c), sel: !isNew && c.id === sel, def: activeCut?.id === c.id })),
    isNew, safeZ: String(plasmaSettings.safeZ), overcut: String(plasmaSettings.overcut), useZ: plasmaSettings.useZ,
    dupOff: isNew || !sel, upOff: isNew || cuts[0]?.id === sel, downOff: isNew || cuts[cuts.length - 1]?.id === sel,
  };
}
function rustEditor() {
  const cut = isNew ? null : getCut(sel), src = editorSrc(cut);
  return {
    id: cut ? cut.id : null, head: cut ? { color: cut.color, name: cut.name } : null,
    name: src.name, color: src.color, material: src.material, notes: src.notes || "",
    vals: { thick: String(src.thickness), amps: String(src.amps), speed: String(src.speed), kerf: String(src.kerf), lead: String(src.leadIn),
      leadout: String(src.leadOut), ph: String(src.pierceHeight), pd: String(src.pierceDelay), ch: String(src.cutHeight) },
    colors: LAYER_COLORS, mats: MAT_SUGGEST.map(m => t("plib.mat." + m)), canDel: !!cut && getCuts().length > 1,
  };
}
function rustHost() {
  const pf = (v: string) => parseFloat(v);
  return {
    select: (id: string) => { sel = id; isNew = false; renderPlasmaLibPage(); },
    def: (id: string) => setActiveCut(id),
    add: () => { isNew = true; renderPlasmaLibPage(); },
    presets: () => openPlasmaPresetDialog(id => { sel = id; isNew = false; renderPlasmaLibPage(); }),
    dup: () => { if (!sel) return; const c = duplicateCut(sel); if (c) { sel = c.id; renderPlasmaLibPage(); } },
    up: () => { if (sel) moveCut(sel, -1); },
    down: () => { if (sel) moveCut(sel, 1); },
    useZ: (b: boolean) => setPlasmaSettings({ useZ: b }),
    setting: (key: "safeZ" | "overcut", v: string) => { setPlasmaSettings({ [key]: pf(v) }); return String(plasmaSettings[key]); },
    preview: (json: string) => {
      const { color, vals: v } = JSON.parse(json);
      const c = { color, pierceHeight: nz(pf(v.ph)), cutHeight: nz(pf(v.ch)), pierceDelay: nz(pf(v.pd)), leadIn: nz(pf(v.lead)), kerf: nz(pf(v.kerf)), thickness: nz(pf(v.thick)) };
      return JSON.stringify({ svg: plasmaPreviewSvg(c), label: previewLabel(nz(pf(v.speed)), c) });
    },
    ok: (json: string) => {
      const d = JSON.parse(json), v = d.vals;
      saveCut(d.id, {
        name: d.name, color: d.color, speed: pf(v.speed), kerf: pf(v.kerf), leadIn: pf(v.lead), leadOut: pf(v.leadout),
        pierceHeight: pf(v.ph), pierceDelay: pf(v.pd), cutHeight: pf(v.ch), material: d.material, thickness: pf(v.thick) || 0, amps: pf(v.amps) || 0, notes: d.notes,
      });
    },
    cancel: () => { isNew = false; renderPlasmaLibPage(); },
    del: (id: string) => { const c = getCut(id); if (c) delCut(c); },
  };
}

const nz = (v: number) => (Number.isFinite(v) && v >= 0 ? v : 0);
const previewLabel = (speed: number, c: { kerf: number; pierceDelay: number }) => t("plasma.info", { f: f2(speed), k: f2(c.kerf), d: f2(c.pierceDelay) });
/** Werte für den Editor: der Schnitt, oder Startwerte für einen neuen (Farbe: die erste noch freie) */
function editorSrc(cut: PlasmaCut | null): PlasmaCut {
  const used = new Set(getCuts().map(c => c.color));
  return cut ? { ...cut } : {
    id: "", name: "", color: LAYER_COLORS.find(c => !used.has(c)) || LAYER_COLORS[0],
    speed: 1500, kerf: 1.5, pierceHeight: 3.8, pierceDelay: 0.5, cutHeight: 1.5, leadIn: 3, leadOut: 0,
    material: "", thickness: 0, amps: 0, notes: ""
  };
}
/** Speichern: bestehenden Schnitt ändern oder neuen anlegen */
function saveCut(id: string | null, data: Partial<PlasmaCut>) {
  if (id) { updateCut(id, data); sel = id; }
  else { const n = addCut(data); sel = n.id; isNew = false; }
  renderPlasmaLibPage();
}
function delCut(cut: PlasmaCut) {
  if (!window.confirm(t("laser.confirmDelete", { name: cut.name }))) return;
  sel = null;
  removeCut(cut.id);
  renderPlasmaLibPage();
}
