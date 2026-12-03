/**
 * WERKZEUG-EDITOR – wie der Werkzeug-Dialog in Estlcam
 *
 *   - Art per Bild wählen: Schaftfräser, Kugelfräser, Torusfräser, V-Stichel, Fasenfräser,
 *     Senker, Bohrer, Anbohrer, Reibahle, Planfräser
 *   - Schneidenzahl (1, 2, 3, 4, 6 …) mit Ansicht von unten, Spiral-Richtung
 *     (aufwärts / abwärts / Kompression / gerade), Schneidstoff (Hartmetall / HSS)
 *   - Maße passend zur Art (Winkel nur bei Kegel-Werkzeugen, Eckenradius nur beim Torusfräser …)
 *   - große Zeichnung mit Bemaßung, die sich beim Tippen mitändert
 *   - Schnittdaten (Drehzahl, Vorschub, Eintauchen, Zustellung) + Rechner nach Material
 *
 * Benutzt an zwei Stellen:
 *   openToolDialog()  – Fenster (aus dem CAM-Bereich: ＋ / ✎), Feld-IDs "tl-…"
 *   renderToolPage()  – Reiter "Werkzeuge": Liste links, Editor rechts, Einstellungen, IDs "tp-…"
 */
import { parseDial, RIGIDITIES, ROUTER_MODELS } from "../routerDial";
import { t, keysWithPrefix } from "../i18n/i18n";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";
import {
  MillingTool, ToolType, Helix, TOOL_TYPES, CONE_TYPES, cutDiameter, materialName, TYPE_DEFAULTS, typeGeom, MATERIALS,
  calcCutData, routerDial, toolSettings, setToolSettings, getTools, getTool, addTool, updateTool, removeTool,
  duplicateTool, swapTools, activeTool, setActiveTool, toolNumber, toolColor, toolTypeName, fmt,
  sanitize, DEFAULT_PLUNGE, DEFAULT_RAMP, TOOLS_CHANGED
} from "../toolLibrary";
import { COATINGS, COATING_LABEL } from "../toolCoating";
import { openMaterialDb } from "./materialDbDialog";
import { loadNow } from "../calcOpsRust";
import { toolSideSvg, toolEndSvg, toolIconSvg, coneHeight } from "../toolGraphics";
import { fmtDia, fmtFeed, isInch } from "../units";

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}

const FLUTE_CHOICES = [1, 2, 3, 4, 6];

/** Vorschlag für den Namen, z. B. "3 mm Schaftfräser 2-schneidig" oder "V-Stichel 60° Ø6" */
export function autoToolName(x: { type: ToolType; diameter: number; flutes: number; angle: number; pitch?: number; threadSingle?: boolean }): string {
  const typ = toolTypeName(x);
  if (x.type === "vbit" || x.type === "chamfer" || x.type === "countersink" || x.type === "spotdrill") return t("tl.autoNameAngle", { type: typ, a: fmt(x.angle), d: fmt(x.diameter) });
  if (x.type === "threadmill") return x.threadSingle
    ? t("tl.autoNameSingle", { type: typ, d: fmt(x.diameter) })
    : t("tl.autoNamePitch", { type: typ, p: fmt(x.pitch || 1), d: fmt(x.diameter) });
  return t("tl.autoName", { d: fmt(x.diameter), type: typ, z: x.flutes });
}

// ---------------------------------------------------------------------
// Gemeinsame Rechnungen (bisheriger Editor und Rust-Editor src-ui/tooled.rs)
// ---------------------------------------------------------------------

/** Startwerte des Editors: das Werkzeug, oder ein neues der Art nt (Name leer, bekommt einen Vorschlag) */
function editorSrc(tool: MillingTool | null, nt: ToolType): MillingTool {
  const src: MillingTool = tool ? { ...tool } : sanitize({
    id: "", name: "", type: nt, ...TYPE_DEFAULTS[nt], stepZ: 1.5, feedrate: 1000, rpm: 15000, plungeFeed: DEFAULT_PLUNGE, rampAngle: DEFAULT_RAMP
  });
  if (!tool) src.name = ""; // sanitize setzt "?" – neues Werkzeug bekommt einen Namensvorschlag
  return src;
}

/** Belastung bei voller Nutbreite (cutLoad.ts) als HTML, null = nichts zeigen */
function loadHtml(g: MillingTool, mat: string): string | null {
  const r = loadNow(g, mat, calcCutData(g, mat), toolSettings.spindleW, toolSettings.maxRpm);
  if (!r) return null;
  const n = (v: number, d: number) => (Math.round(v * 10 ** d) / 10 ** d).toLocaleString(undefined, { maximumFractionDigits: d });
  const w = (v: number) => n(v, v < 10 ? 1 : 0);
  return `<div>${esc(t("load.line", { mat: materialName(mat), fz: n(r.fz, 4), q: n(r.q, 2) }))}</div>`
    + (r.watt ? `<div>${esc(t("load.power", { a: w(r.watt[0]), b: w(r.watt[1]) }))}${r.avail ? ` ${esc(t("load.avail", { w: w(r.avail) }))}` : ""}</div>` : `<div class="te-load-dim">${esc(t("load.noPower"))}</div>`)
    + r.warn.map(x => `<div class="te-load-warn">⚠ ${esc(t("load.warn." + x))}</div>`).join("");
}

/** Wählrad-Stellung zur Drehzahl, null = keine Anzeige */
function dialText(rpm: number): string | null {
  const dial = routerDial(rpm);
  return dial ? t(dial.out ? "tl.dialOut." + dial.out : "tl.dialPos", { pos: dial.pos, rpm: dial.rpm }) : null;
}

/** Prüfung beim Speichern: welches Feld ist falsch (ohne „#präfix“), null = alles gut */
function badField(name: string, val: (id: string) => number, realGiven: boolean, g: MillingTool, type: ToolType): string | null {
  if (!name) return "name";
  const dia = val("dia");
  if (!(dia > 0)) return "dia";
  const w = val("wear");
  if (w && !(Math.abs(w) <= Math.min(1, dia / 2))) return realGiven ? "real" : "wear";
  if ((type === "vbit" || type === "chamfer" || type === "taper") && !(g.tipDia < g.diameter)) return "tip";
  if ((CONE_TYPES.includes(type) || type === "threadmill") && !(val("angle") >= 10 && val("angle") <= 170)) return "angle";
  if (type === "taper" && !(val("angle") >= 1 && val("angle") <= 60)) return "angle";
  if (type === "threadmill" && !(val("pitch") >= 0.2 && val("pitch") <= 10)) return "pitch";
  return null;
}

/** Feldwerte (Texte) des Rust-Editors → Werkzeug, genau wie read() im bisherigen Editor */
type RawTool = Record<string, string> & { single: boolean | string };
function toolFromRaw(r: RawTool, id: string): MillingTool {
  const v = (k: string) => parseFloat(String(r[k]));
  return sanitize({
    id: id || "x", name: String(r.name).trim() || "?", type: r.type as ToolType,
    diameter: v("dia"), shankDia: v("shank"), fluteLen: v("flutelen"), length: v("len"),
    angle: v("angle"), tipDia: v("tip"), cornerR: v("corner"), flutes: v("flutes"), pitch: v("pitch"),
    threadSingle: !!r.single, neckDia: v("neck"), wearOffset: v("wear"),
    helix: r.helix, toolMat: r.tmat, coating: r.coat,
    rpm: v("rpm"), feedrate: v("feed"), plungeFeed: v("plunge"), rampAngle: v("ramp"), stepZ: v("stepz"),
    notes: r.notes
  });
}

/** Daten für den Rust-Editor */
function rustEditData(tool: MillingTool | null, h: EditorHandlers) {
  const src = editorSrc(tool, h.newType || "endmill"), isNew = !tool;
  return {
    isNew, compact: !!h.compact, canDel: !!h.onDelete, canCancel: !!h.onCancel, type: src.type,
    lastAuto: isNew ? "" : (src.name === autoToolName(src) ? src.name : null),
    v: {
      name: src.name, dia: String(src.diameter), real: src.wearOffset ? String(+(src.diameter - src.wearOffset).toFixed(4)) : "", realPh: String(src.diameter),
      wear: String(src.wearOffset ?? 0), shank: String(src.shankDia), flutelen: String(src.fluteLen), len: String(src.length), angle: String(src.angle),
      neck: String(src.neckDia ?? TYPE_DEFAULTS.threadmill.neckDia ?? 0), pitch: String(src.pitch ?? TYPE_DEFAULTS.threadmill.pitch ?? 1),
      tip: String(src.tipDia), corner: String(src.cornerR), flutes: String(src.flutes), helix: src.helix, tmat: src.toolMat === "hss" ? "hss" : "carbide",
      coat: src.coating || "none", rpm: String(src.rpm), feed: String(src.feedrate), plunge: String(src.plungeFeed ?? DEFAULT_PLUNGE),
      ramp: String(src.rampAngle ?? 0), stepz: String(src.stepZ), notes: src.notes || "", mat: toolSettings.material,
    },
    single: !!(src.threadSingle ?? TYPE_DEFAULTS.threadmill.threadSingle),
    types: TOOL_TYPES.map(ty => ({ ty, html: typeButtonHtml(ty), tip: t("tl.typeTip." + ty) })),
    cones: CONE_TYPES,
    coats: COATINGS.map(c => ({ v: c, label: c === "none" ? t("tl.coat.none") : COATING_LABEL[c] })),
    mats: MATERIALS.map(m => ({ id: m.id, name: materialName(m.id) })),
  };
}

/** Rechnungen für den Rust-Editor (Bilder, Vorschläge, Rechner, Speichern) */
function rustEditHost(tool: MillingTool | null, h: EditorHandlers) {
  const raw = (json: string) => JSON.parse(json) as RawTool;
  return {
    refresh: (json: string) => {
      const r = raw(json), g = toolFromRaw(r, tool?.id || ""), ty = r.type as ToolType, cone = CONE_TYPES.includes(ty);
      const w = h.compact ? 210 : 250, hh = h.compact ? 250 : 300;
      return JSON.stringify({
        side: toolSideSvg(g, { w, h: hh, dims: true, t }), end: toolEndSvg(g, h.compact ? 70 : 84), endLabel: t("tl.flutesN", { n: g.flutes }),
        load: loadHtml(g, r.mat), dial: dialText(g.rpm), flPh: cone || ty === "taper" ? fmt(coneHeight(g)) : "", flutes: g.flutes, auto: autoToolName(g),
      });
    },
    defaults: (ty: ToolType) => {
      const d = TYPE_DEFAULTS[ty];
      return JSON.stringify({
        angle: String(d.angle), tip: String(d.tipDia), corner: String(d.cornerR), flutes: String(d.flutes), pitch: d.pitch ? String(d.pitch) : null,
        neck: d.neckDia ? String(d.neckDia) : null, single: d.threadSingle ?? null, helix: d.helix, dia: String(d.diameter), shank: String(d.shankDia),
        len: String(d.length), flutelen: String(d.fluteLen), prevDia: d.shankDia === d.diameter ? d.diameter : null,
      });
    },
    calc: (json: string) => {
      const r = raw(json), mat = r.mat, g = toolFromRaw(r, tool?.id || "");
      const c = calcCutData(g, mat);
      const text = t("tl.calcRes", { fz: c.fz, z: g.flutes, mat: materialName(mat) }) + (c.limited ? " " + t("tl.calcLimited") : "");
      if (toolSettings.material !== mat) setToolSettings({ material: mat });
      return JSON.stringify({ rpm: String(c.rpm), feed: String(c.feedrate), plunge: String(c.plungeFeed), stepz: String(c.stepZ), text });
    },
    ok: (json: string) => {
      const r = raw(json), g = toolFromRaw(r, tool?.id || ""), name = String(r.name).trim();
      const bad = badField(name, k => parseFloat(String(r[k])), !!r.real, g, r.type as ToolType);
      if (bad) return bad;
      const data: Partial<MillingTool> = { ...g, name };
      delete (data as any).id;
      h.onSave(data);
      return "";
    },
    cancel: () => h.onCancel?.(),
    del: () => h.onDelete?.(),
  };
}

const typeButtonHtml = (ty: ToolType) => `
      ${toolIconSvg(typeGeom(ty), 30, 46)}<span>${esc(t("tl.type." + ty))}</span>`;
const rustTexts = () => Object.fromEntries([...keysWithPrefix("tl."), ...keysWithPrefix("tool."), "lib.namePh", "unit.rpm", "dlg.cancel", "load.tip", "matdb.btnTip"].map(k => [k, t(k)]));

// ---------------------------------------------------------------------
// Editor (HTML + Logik)
// ---------------------------------------------------------------------

interface EditorHandlers {
  onSave: (data: Partial<MillingTool>) => void;
  onCancel?: () => void;
  /** Rückgabe true = gelöscht (das Rust-Fenster schließt dann) */
  onDelete?: () => void | boolean;
  compact?: boolean;
  newType?: ToolType;   // neues Werkzeug mit dieser Art beginnen (aktiver Filter)
}

function editorHtml(p: string, src: MillingTool, isNew: boolean, h: EditorHandlers): string {
  const num = (key: string, id: string, value: number, step: string, unit: string, cls = "", tipKey = "") => `
    <label class="te-row ${cls}" ${tipKey ? `data-tip="${esc(t(tipKey))}"` : ""}><span>${esc(t(key))}</span>
      <span class="dlg-num"><input id="${p}${id}" type="number" value="${value}" min="0" step="${step}"><em>${unit}</em></span></label>`;
  const typeBtns = TOOL_TYPES.map(ty => `
    <button type="button" class="te-type${ty === src.type ? " active" : ""}" data-type="${ty}" data-tip="${esc(t("tl.typeTip." + ty))}">${typeButtonHtml(ty)}</button>`).join("");
  const fluteBtns = FLUTE_CHOICES.map(z => `<button type="button" class="te-flute${z === src.flutes ? " active" : ""}" data-z="${z}">${z}</button>`).join("");
  const matOpts = MATERIALS.map(m => `<option value="${m.id}"${m.id === toolSettings.material ? " selected" : ""}>${esc(materialName(m.id))}</option>`).join("");
  return `
    <div class="te${h.compact ? " te-compact" : ""}">
      <label class="te-row te-name"><span>${esc(t("tool.name"))}</span>
        <input id="${p}name" type="text" value="${esc(src.name)}" placeholder="${esc(t("lib.namePh"))}"></label>
      <div class="te-types" id="${p}types">${typeBtns}</div>
      <div class="te-main">
        <div class="te-preview">
          <div class="te-side" id="${p}side"></div>
          <div class="te-endbox">
            <div id="${p}end"></div>
            <div class="te-end-label" id="${p}endlabel"></div>
          </div>
        </div>
        <div class="te-fields">
          <fieldset><legend>${esc(t("tl.geometry"))}</legend>
            ${num("tool.dia", "dia", src.diameter, "0.1", "mm", "", "tl.diaTip")}
            <label class="te-row te-wear" data-tip="${esc(t("tl.realDiaTip"))}"><span>${esc(t("tl.g.realDia"))}</span>
              <span class="dlg-num"><input id="${p}real" type="number" value="${src.wearOffset ? +(src.diameter - src.wearOffset).toFixed(4) : ""}" placeholder="${src.diameter}" min="0" step="0.01"><em>mm</em></span></label>
            ${num("tl.g.wear", "wear", src.wearOffset ?? 0, "0.01", "mm", "te-wear", "tl.wearTip")}
            ${num("tl.g.shank", "shank", src.shankDia, "0.1", "mm")}
            ${num("tl.g.fluteLen", "flutelen", src.fluteLen, "0.5", "mm", "", "tl.fluteLenTip")}
            ${num("tl.g.length", "len", src.length, "1", "mm", "", "tl.lengthTip")}
            ${num("tl.g.angle", "angle", src.angle, "1", "°", "te-cone")}
            <label class="te-row te-single" data-tip="${esc(t("tl.singleTip"))}"><span>${esc(t("tl.single"))}</span>
              <input id="${p}single" type="checkbox" style="width:auto;"${src.threadSingle ?? TYPE_DEFAULTS.threadmill.threadSingle ? " checked" : ""}></label>
            ${num("tl.g.neck", "neck", src.neckDia ?? TYPE_DEFAULTS.threadmill.neckDia ?? 0, "0.05", "mm", "te-neck", "tl.neckTip")}
            ${num("tl.g.pitch", "pitch", src.pitch ?? TYPE_DEFAULTS.threadmill.pitch ?? 1, "0.05", "mm", "te-pitch", "tl.pitchTip")}
            ${num("tl.g.tip", "tip", src.tipDia, "0.05", "mm", "te-tip", "tl.tipTip")}
            <div class="te-calc-res te-taper">${esc(t("tl.taperHint"))}</div>
            ${num("tl.g.corner", "corner", src.cornerR, "0.1", "mm", "te-corner")}
            <div class="te-row"><span>${esc(t("tl.g.flutes"))}</span>
              <span class="te-flutes">${fluteBtns}<input id="${p}flutes" type="number" min="1" max="12" step="1" value="${src.flutes}"></span></div>
            <label class="te-row te-helix-row" data-tip="${esc(t("tl.helixTip"))}"><span>${esc(t("tl.g.helix"))}</span>
              <select id="${p}helix">
                ${(["up", "down", "compression", "straight"] as Helix[]).map(x => `<option value="${x}"${x === src.helix ? " selected" : ""}>${esc(t("tl.helix." + x))}</option>`).join("")}
              </select></label>
            <label class="te-row"><span>${esc(t("tl.g.toolMat"))}</span>
              <select id="${p}tmat">
                <option value="carbide"${src.toolMat !== "hss" ? " selected" : ""}>${esc(t("tl.tmat.carbide"))}</option>
                <option value="hss"${src.toolMat === "hss" ? " selected" : ""}>${esc(t("tl.tmat.hss"))}</option>
              </select></label>
            <label class="te-row" data-tip="${esc(t("tl.coatTip"))}"><span>${esc(t("tl.g.coating"))}</span>
              <select id="${p}coat">
                ${COATINGS.map(c => `<option value="${c}"${c === (src.coating || "none") ? " selected" : ""}>${esc(c === "none" ? t("tl.coat.none") : COATING_LABEL[c])}</option>`).join("")}
              </select></label>
          </fieldset>
          <fieldset><legend>${esc(t("tl.cutting"))}</legend>
            ${num("tool.rpm", "rpm", src.rpm, "500", esc(t("unit.rpm")))}
            <div class="te-calc-res te-dial" id="${p}dial"></div>
            ${num("tool.feed", "feed", src.feedrate, "50", "mm/min")}
            ${num("tool.plunge", "plunge", src.plungeFeed ?? DEFAULT_PLUNGE, "50", "mm/min")}
            ${num("tool.ramp", "ramp", src.rampAngle ?? 0, "0.5", "°", "", "tool.rampTip")}
            ${num("tool.stepz", "stepz", src.stepZ, "0.1", "mm")}
            <div class="te-calc" data-tip="${esc(t("tl.calcTip"))}">
              <select id="${p}mat">${matOpts}</select>
              <button type="button" id="${p}calc" class="btn-secondary">🧮 ${esc(t("tl.calc"))}</button>
            </div>
            <div class="te-calc-res" id="${p}calcres"></div>
            <div class="te-load" id="${p}load" data-tip="${esc(t("load.tip"))}"></div>
          </fieldset>
          <label class="te-row te-notes"><span>${esc(t("tl.notes"))}</span>
            <textarea id="${p}notes" rows="2" placeholder="${esc(t("tl.notesPh"))}">${esc(src.notes || "")}</textarea></label>
        </div>
      </div>
      <div class="dlg-buttons">
        ${h.onDelete ? `<button id="${p}del" class="btn-secondary dlg-danger" data-tip="${esc(t("tool.deleteTip"))}">🗑</button>` : ""}
        ${h.onCancel ? `<button id="${p}cancel" class="btn-secondary" style="flex:1;">${esc(t("dlg.cancel"))}</button>` : ""}
        <button id="${p}ok" class="btn-primary" style="flex:2;">✔ ${esc(t(isNew ? "tool.create" : "tool.save"))}</button>
      </div>
    </div>`;
}

/** Editor in `root` aufbauen. Gibt eine Funktion zurück, die die aktuellen Werte liefert. */
function mountEditor(root: HTMLElement, p: string, tool: MillingTool | null, h: EditorHandlers) {
  const isNew = !tool;
  const src = editorSrc(tool, h.newType || "endmill");
  root.innerHTML = editorHtml(p, src, isNew, h);
  const q = <T extends HTMLElement = HTMLInputElement>(id: string) => root.querySelector("#" + p + id) as T;
  // Verschleiß darf auch negativ sein (Fräser schneidet größer, z. B. durch Rundlauffehler)
  q("wear").min = "-1"; q("wear").max = "1";
  let type: ToolType = src.type;
  // Name automatisch vorschlagen, solange man ihn nicht selbst geändert hat
  let lastAuto = isNew ? "" : (src.name === autoToolName(src) ? src.name : null);

  const val = (id: string) => parseFloat(q(id).value);
  const read = (): MillingTool => sanitize({
    id: src.id || "x", name: q("name").value.trim() || "?", type,
    diameter: val("dia"), shankDia: val("shank"), fluteLen: val("flutelen"), length: val("len"),
    angle: val("angle"), tipDia: val("tip"), cornerR: val("corner"), flutes: val("flutes"), pitch: val("pitch"),
    threadSingle: q("single").checked, neckDia: val("neck"), wearOffset: val("wear"),
    helix: q<HTMLSelectElement>("helix").value, toolMat: q<HTMLSelectElement>("tmat").value, coating: q<HTMLSelectElement>("coat").value,
    rpm: val("rpm"), feedrate: val("feed"), plungeFeed: val("plunge"), rampAngle: val("ramp"), stepZ: val("stepz"),
    notes: q<HTMLTextAreaElement>("notes").value
  });

  /** Belastung bei voller Nutbreite (cutLoad.ts) */
  const showLoad = (g: MillingTool) => {
    const el = q<HTMLElement>("load"), html = loadHtml(g, q<HTMLSelectElement>("mat").value);
    el.style.display = html !== null ? "" : "none";
    if (html !== null) el.innerHTML = html;
  };
  const refresh = () => {
    const g = read();
    root.querySelectorAll<HTMLElement>(".te-type").forEach(b => b.classList.toggle("active", b.dataset.type === type));
    const cone = CONE_TYPES.includes(type);
    root.querySelectorAll<HTMLElement>(".te-cone").forEach(e => { e.style.display = cone || type === "threadmill" || type === "taper" ? "" : "none"; });
    const single = type === "threadmill" && q("single").checked;
    root.querySelectorAll<HTMLElement>(".te-single").forEach(e => { e.style.display = type === "threadmill" ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".te-neck").forEach(e => { e.style.display = single ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".te-pitch").forEach(e => { e.style.display = type === "threadmill" && !single ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".te-tip").forEach(e => { e.style.display = type === "vbit" || type === "chamfer" || type === "taper" ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".te-taper").forEach(e => { e.style.display = type === "taper" ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".te-corner").forEach(e => { e.style.display = type === "bullnose" ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".te-wear").forEach(e => { e.style.display = cone || type === "taper" ? "none" : ""; });
    root.querySelectorAll<HTMLElement>(".te-helix-row").forEach(e => { e.style.display = cone && type !== "drill" ? "none" : ""; });
    // Schneidenlänge 0 = automatisch (Kegelhöhe)
    const fl = q("flutelen");
    fl.placeholder = cone || type === "taper" ? fmt(coneHeight(g)) : "";
    root.querySelectorAll<HTMLElement>(".te-flute").forEach(b => b.classList.toggle("active", +b.dataset.z! === g.flutes));
    const w = h.compact ? 210 : 250, hh = h.compact ? 250 : 300;
    q<HTMLElement>("side").innerHTML = toolSideSvg(g, { w, h: hh, dims: true, t });
    q<HTMLElement>("end").innerHTML = toolEndSvg(g, h.compact ? 70 : 84);
    q<HTMLElement>("endlabel").textContent = t("tl.flutesN", { n: g.flutes });
    showLoad(g);
    const dial = dialText(g.rpm), de = q<HTMLElement>("dial");
    de.style.display = dial !== null ? "" : "none";
    if (dial !== null) de.textContent = dial;
    if (lastAuto !== null && (q("name").value === lastAuto || q("name").value === "")) {
      lastAuto = autoToolName(g);
      q("name").value = lastAuto;
    }
  };

  // Art wählen: Winkel/Spitze/Radius/Spirale/Schneiden auf typische Werte, bei neuem Werkzeug alle Maße
  q<HTMLElement>("types").addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest(".te-type") as HTMLElement | null;
    if (!b) return;
    type = b.dataset.type as ToolType;
    const d = TYPE_DEFAULTS[type];
    const set = (id: string, v: number | string) => { q(id).value = String(v); };
    set("angle", d.angle); set("tip", d.tipDia); set("corner", d.cornerR); set("flutes", d.flutes);
    if (d.pitch) set("pitch", d.pitch);
    if (d.neckDia) set("neck", d.neckDia);
    if (d.threadSingle !== undefined) q("single").checked = d.threadSingle;
    q<HTMLSelectElement>("helix").value = d.helix;
    if (isNew) { set("dia", d.diameter); set("shank", d.shankDia); set("len", d.length); prevDia = d.shankDia === d.diameter ? d.diameter : NaN; }
    set("flutelen", d.fluteLen);
    refresh();
  });
  root.querySelectorAll<HTMLElement>(".te-flute").forEach(b => b.addEventListener("click", () => { q("flutes").value = b.dataset.z!; refresh(); }));
  // Schaft-Ø zieht beim Ändern des Durchmessers mit, solange er gleich groß war
  let prevDia = src.diameter;
  root.querySelectorAll("input, select, textarea").forEach(el => el.addEventListener("input", () => {
    const id = (el as HTMLElement).id;
    if (id === p + "name") { lastAuto = null; return; }
    // Gemessener Ø und Verschleiß hängen zusammen: Verschleiß = Nenn-Ø − gemessener Ø
    if (id === p + "real" || id === p + "dia") {
      const real = val("real"), d = val("dia");
      if (real > 0 && d > 0) q("wear").value = String(+(d - real).toFixed(4));
      else if (id === p + "real") q("wear").value = "0";
    }
    if (id === p + "wear") {
      const w = val("wear"), d = val("dia");
      q("real").value = w && d > 0 ? String(+(d - w).toFixed(4)) : "";
    }
    if (id === p + "dia") {
      const d = val("dia");
      const cone = type === "vbit" || type === "chamfer" || type === "countersink" || type === "facemill" || type === "taper";
      if (!cone && d > 0 && Math.abs(val("shank") - prevDia) < 1e-6) q("shank").value = String(d);
      if (d > 0) prevDia = d;
      q("real").placeholder = d > 0 ? String(d) : "";
    }
    refresh();
  }));

  // Rechner
  q<HTMLButtonElement>("calc").addEventListener("click", () => {
    const mat = q<HTMLSelectElement>("mat").value;
    // sofort in Rust (cutdata.rs als WebAssembly), sonst im Fenster
    const r = calcCutData(read(), mat);
    q("rpm").value = String(r.rpm); q("feed").value = String(r.feedrate);
    q("plunge").value = String(r.plungeFeed); q("stepz").value = String(r.stepZ);
    q<HTMLElement>("calcres").textContent = t("tl.calcRes", { fz: r.fz, z: read().flutes, mat: materialName(mat) })
      + (r.limited ? " " + t("tl.calcLimited") : "");
    if (toolSettings.material !== mat) setToolSettings({ material: mat });
    refresh();
  });

  const ok = () => {
    const name = q("name").value.trim();
    const g = read();
    const bad = badField(name, val, !!q("real").value, g, type);
    if (bad) { q(bad).focus(); q(bad).classList.add("dlg-invalid"); return; }
    const data: Partial<MillingTool> = { ...g, name };
    delete (data as any).id;
    h.onSave(data);
  };
  q<HTMLButtonElement>("ok").onclick = ok;
  if (h.onCancel) q<HTMLButtonElement>("cancel").onclick = h.onCancel;
  if (h.onDelete) q<HTMLButtonElement>("del").onclick = h.onDelete;
  // Enter speichert – am Editor selbst, nicht am bleibenden Behälter: dort sammelten sich die Horcher früherer Auswahlen,
  // und Enter schrieb die Feldwerte auch in die vorher gewählten Einträge
  (root.firstElementChild as HTMLElement).addEventListener("keydown", (e) => {
    if ((e as KeyboardEvent).key === "Enter" && (e.target as HTMLElement).tagName !== "TEXTAREA") { e.preventDefault(); ok(); }
  });
  refresh();
  return { read, focusName: () => { const n = q("name"); n.focus(); n.select(); } };
}

// ---------------------------------------------------------------------
// Dialog (aus dem CAM-Bereich)
// ---------------------------------------------------------------------

/**
 * Öffnet den Werkzeug-Dialog. Ohne Werkzeug = neues Werkzeug anlegen.
 * onDone bekommt das gespeicherte Werkzeug (oder null bei Abbruch/Löschen).
 */
export function openToolDialog(tool: MillingTool | null, onDone?: (tool: MillingTool | null) => void) {
  if (options.rust2d) {
    // Rust-Fenster (src-ui/tooled.rs); ohne Rust oder Schalter inzwischen aus das bisherige
    void loadRustUi().then(ui => (ui?.open_tool_dialog && options.rust2d ? openToolDialogRust(ui, tool, onDone) : openToolDialogTs(tool, onDone)));
    return;
  }
  openToolDialogTs(tool, onDone);
}

function openToolDialogRust(ui: any, tool: MillingTool | null, onDone?: (tool: MillingTool | null) => void) {
  document.getElementById("tool-dialog-overlay")?.remove();
  // das Fenster schließt Rust selbst (nach Speichern, Abbrechen, Löschen, Escape)
  const h: EditorHandlers = {
    compact: true,
    onSave: (data) => {
      if (tool) { updateTool(tool.id, data); onDone?.(getTool(tool.id)); }
      else onDone?.(addTool(data));
    },
    onCancel: () => onDone?.(null),
    onDelete: tool && getTools().length > 1 ? () => {
      if (!window.confirm(t("tool.confirmDelete", { name: tool.name }))) return false;
      removeTool(tool.id);
      onDone?.(null);
      return true;
    } : undefined
  };
  ui.open_tool_dialog(JSON.stringify(rustTexts()), t(tool ? "tool.editTitle" : "tool.newTitle"), JSON.stringify(rustEditData(tool, h)), rustEditHost(tool, h));
}

function openToolDialogTs(tool: MillingTool | null, onDone?: (tool: MillingTool | null) => void) {
  document.getElementById("tool-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "tool-dialog-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `<div class="dlg-box te-dlg" role="dialog"><h3>🛠️ ${esc(t(tool ? "tool.editTitle" : "tool.newTitle"))}</h3><div class="te-host"></div></div>`;
  document.body.appendChild(ov);
  const close = (r: MillingTool | null) => { ov.remove(); onDone?.(r); };
  const ed = mountEditor(ov.querySelector(".te-host") as HTMLElement, "tl-", tool, {
    compact: true,
    onSave: (data) => {
      if (tool) { updateTool(tool.id, data); close(getTool(tool.id)); }
      else close(addTool(data));
    },
    onCancel: () => close(null),
    onDelete: tool && getTools().length > 1 ? () => {
      if (!window.confirm(t("tool.confirmDelete", { name: tool.name }))) return;
      removeTool(tool.id);
      close(null);
    } : undefined
  });
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(null); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(null); });
  setTimeout(() => ed.focusName(), 0);
}

// ---------------------------------------------------------------------
// Seite "Werkzeuge"
// ---------------------------------------------------------------------

let pageSel: string | null = null;   // gerade bearbeitetes Werkzeug (null = neues)
let pageNew = false;
/** wer das Gerüst gezeichnet hat (Schalter „Rust“ umgestellt → neu aufbauen) */
let skel: "" | "ts" | "rust" = "";

// Filter nach Art + Suche (viele Werkzeuge, z. B. aus einer Fusion-360-Bibliothek)
const FILTER_KEY = "cnc_craft_tool_filter";
const CLOSED_KEY = "cnc_craft_tool_groups_closed";
const lsGet = (k: string) => { try { return localStorage.getItem(k); } catch { return null; } };
const lsSet = (k: string, v: string) => { try { localStorage.setItem(k, v); } catch { /* egal */ } };
let typeFilter: ToolType | "all" = (TOOL_TYPES as string[]).includes(lsGet(FILTER_KEY) || "") ? lsGet(FILTER_KEY) as ToolType : "all";
let search = "";
const closedGroups = new Set<string>(((): string[] => { try { return JSON.parse(lsGet(CLOSED_KEY) || "[]"); } catch { return []; } })());

function setTypeFilter(f: ToolType | "all") { typeFilter = f; lsSet(FILTER_KEY, f); }

/** Passt das Werkzeug zur Suche? Alle Wörter müssen vorkommen (Name, Notiz, Art, Ø, T-Nummer) */
function matchesSearch(tl: MillingTool): boolean {
  const words = search.toLowerCase().replace(/,/g, ".").split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const hay = `t${toolNumber(tl)} ${tl.name} ${tl.notes || ""} ${toolTypeName(tl)} ø${fmt(tl.diameter)} ${fmt(tl.diameter)}mm`.toLowerCase().replace(/,/g, ".");
  return words.every(w => hay.includes(w));
}

/** Sichtbare Werkzeuge in Anzeige-Reihenfolge; grouped = in "Alle" nach Art gruppiert */
function visibleTools(tools: MillingTool[], types: ToolType[]) {
  const grouped = typeFilter === "all" && types.length > 1;
  let vis = tools.filter(tl => (typeFilter === "all" || tl.type === typeFilter) && matchesSearch(tl));
  if (grouped) vis = types.flatMap(ty => vis.filter(tl => tl.type === ty));
  return { vis, grouped };
}

/** Nachbar für ▲▼ in der sichtbaren Liste (in Gruppen nur innerhalb derselben Art) */
function moveNeighbor(tools: MillingTool[], types: ToolType[], dir: -1 | 1): MillingTool | null {
  const { vis, grouped } = visibleTools(tools, types);
  const i = vis.findIndex(tl => tl.id === pageSel);
  const n = i < 0 ? undefined : vis[i + dir];
  if (!n || (grouped && n.type !== vis[i].type)) return null;
  return n;
}

/** Sprache gewechselt: Seite komplett neu aufbauen */
export function renderToolTable() {
  const page = document.getElementById("tool-page");
  if (page) page.innerHTML = "";
  skel = "";
  renderToolPage();
}

export function initToolPage() {
  window.addEventListener(TOOLS_CHANGED, () => renderToolPage(false));
  renderToolPage();
}

/** Seite neu zeichnen. withEditor=false: nur Liste/Einstellungen (Editor-Eingaben bleiben stehen) */
export function renderToolPage(withEditor = true) {
  const page = document.getElementById("tool-page");
  if (!page) return;
  const tools = getTools();
  if (!pageNew && (!pageSel || !getTool(pageSel))) pageSel = activeTool?.id || tools[0]?.id || null;
  if (options.rust2d) {
    // Stand jetzt festhalten wie beim bisherigen Reiter, gezeichnet wird nach dem Laden (src-ui/tooled.rs)
    const st = JSON.stringify(rustPageState()), ed = withEditor ? pageEditor() : null;
    void loadRustUi().then(ui => {
      // Schalter inzwischen aus oder Rust fehlt: der bisherige Reiter zeichnet (mit dem Stand von jetzt)
      if (!ui?.mount_tool_page || !options.rust2d) { renderTs(page, withEditor); return; }
      if (skel !== "rust" || !page.querySelector(".tlp")) { ui.mount_tool_page(page, JSON.stringify(rustTexts()), JSON.stringify({
        rigids: RIGIDITIES.map(r => ({ v: r, label: t("tl.rigid." + r) })), routers: ROUTER_MODELS.map(r => ({ v: r, label: t("tl.router." + r) })),
      }), rustPageHost()); skel = "rust"; }
      ui.tool_page_state(st);
      if (ed) ui.tool_page_editor(JSON.stringify({ head: ed.head, edit: ed.data, focus: ed.focus }), ed.host);
    });
    return;
  }
  renderTs(page, withEditor);
}

/** Liste, Filter und Einstellungen für den Rust-Reiter */
function rustPageState() {
  const tools = getTools();
  const types = TOOL_TYPES.filter(ty => tools.some(tl => tl.type === ty));
  if (typeFilter !== "all" && !types.includes(typeFilter)) setTypeFilter("all");
  const chip = (f: ToolType | "all", label: string, n: number, ico = "") =>
    ({ f, on: typeFilter === f, tip: f === "all" ? null : t("tl.filterTip"), html: `${ico}<span>${esc(label)}</span><em>${n}</em>` });
  const chips = types.length > 1 ? [chip("all", t("tl.filterAll"), tools.length),
    ...types.map(ty => chip(ty, t("tl.type." + ty), tools.filter(tl => tl.type === ty).length, toolIconSvg(typeGeom(ty), 10, 20)))] : [];
  const { vis, grouped } = visibleTools(tools, types);
  const item = (tl: MillingTool) => {
    const def = activeTool?.id === tl.id;
    return {
      kind: "i", id: tl.id, sel: !pageNew && tl.id === pageSel, def, icon: toolIconSvg(tl, 22, 44, toolColor(tl)), color: toolColor(tl), no: `T${toolNumber(tl)}`, name: tl.name,
      info: `${toolTypeName(tl)} · ${fmtDia(tl.diameter)}${tl.wearOffset && !CONE_TYPES.includes(tl.type) && tl.type !== "taper" ? ` (${t("tl.wearInfo", { d: fmt(cutDiameter(tl)) })})` : ""} · ${t("tl.flutesN", { n: tl.flutes })}${tl.type === "threadmill" ? ` · ${tl.threadSingle ? t("tl.single") : `P${fmt(tl.pitch || 1)}`}` : ""}${tl.coating && tl.coating !== "none" ? ` · ${COATING_LABEL[tl.coating]}` : ""} · S${tl.rpm} · ${isInch() ? fmtFeed(tl.feedrate) : "F" + tl.feedrate}`,
      tip: t(def ? "tl.isDefault" : "tl.makeDefault"),
    };
  };
  const rows: any[] = [];
  if (grouped) for (const ty of types) {
    const g = vis.filter(tl => tl.type === ty);
    if (!g.length) continue;
    const open = !!search.trim() || !closedGroups.has(ty);
    rows.push({ kind: "g", ty, open, html: `<span class="tlp-caret">${open ? "▾" : "▸"}</span>${toolIconSvg(typeGeom(ty), 10, 20)}<span>${esc(t("tl.type." + ty))}</span><em>${g.length}</em>` });
    if (open) rows.push(...g.map(item));
  }
  else rows.push(...vis.map(item));
  return {
    chips, rows, isNew: pageNew,
    maxrpm: String(toolSettings.maxRpm), minrpm: String(toolSettings.minRpm), maxfeed: String(toolSettings.maxFeed), spindle: String(toolSettings.spindleW),
    mat: toolSettings.material, mats: MATERIALS.map(m => ({ id: m.id, name: materialName(m.id) })), rigid: toolSettings.rigid, router: toolSettings.router,
    dial: toolSettings.dial, dialRow: toolSettings.router === "own",
    dupOff: pageNew || !pageSel, upOff: pageNew || !moveNeighbor(tools, types, -1), downOff: pageNew || !moveNeighbor(tools, types, 1),
  };
}

/** Editor des Reiters: Kopf, Daten und Rechnungen (wie mountEditor beim bisherigen Reiter) */
function pageEditor() {
  const tool = pageNew ? null : getTool(pageSel);
  const h = pageHandlers(tool);
  return {
    head: tool ? { color: toolColor(tool), no: `T${toolNumber(tool)}`, name: tool.name } : null,
    data: rustEditData(tool, h), host: rustEditHost(tool, h), focus: pageNew,
  };
}
function pageHandlers(tool: MillingTool | null): EditorHandlers {
  return {
    onSave: (data) => {
      if (tool) { updateTool(tool.id, data); pageSel = tool.id; }
      else { const n = addTool(data); pageSel = n.id; pageNew = false; }
      // Art geändert/neu: Filter folgt, damit das Werkzeug sichtbar bleibt
      if (typeFilter !== "all" && data.type && data.type !== typeFilter) setTypeFilter(data.type);
      renderToolPage();
    },
    newType: typeFilter === "all" ? undefined : typeFilter,
    onCancel: pageNew ? () => { pageNew = false; renderToolPage(); } : undefined,
    onDelete: tool && getTools().length > 1 ? () => {
      if (!window.confirm(t("tool.confirmDelete", { name: tool.name }))) return false;
      removeTool(tool.id);
      pageSel = null;
      renderToolPage();
      return true;
    } : undefined
  };
}
function rustPageHost() {
  return {
    chip: (f: ToolType | "all") => chipClick(f),
    search: (v: string) => { search = v; renderToolPage(false); },
    group: (ty: string) => groupClick(ty),
    select: (id: string) => { pageSel = id; pageNew = false; renderToolPage(); },
    def: (id: string) => setActiveTool(id),
    add: () => { pageNew = true; renderToolPage(); },
    dup: () => dupClick(),
    up: () => moveClick(-1),
    down: () => moveClick(1),
    setting: (key: string, v: string) => setToolSettings({ [key]: ["material", "rigid", "router", "dial"].includes(key) ? v : parseFloat(v) } as any),
    dialOk: (v: string) => !!parseDial(v),
    matdb: () => openMaterialDb(),
    all: () => allClick(),
  };
}

// Aktionen des Reiters (bisheriger und Rust-Reiter)
function chipClick(f: ToolType | "all") {
  setTypeFilter(f);
  // gewähltes Werkzeug passt nicht zum Filter: erstes passendes zeigen; neues Werkzeug bekommt die Art des Filters
  const sel = getTool(pageSel);
  const swap = !pageNew && f !== "all" && sel?.type !== f;
  if (swap) pageSel = getTools().find(tl => tl.type === f)?.id || pageSel;
  renderToolPage(pageNew || swap);
}
function groupClick(ty: string) {
  if (!closedGroups.delete(ty)) closedGroups.add(ty);
  lsSet(CLOSED_KEY, JSON.stringify([...closedGroups]));
  renderToolPage(false);
}
function dupClick() {
  if (!pageSel) return;
  const c = duplicateTool(pageSel);
  if (c) { pageSel = c.id; renderToolPage(); }
}
/** ▲▼ tauscht mit dem Nachbarn in der sichtbaren Liste (gefiltert/gruppiert: gleiche Art) */
function moveClick(dir: -1 | 1) {
  const tools = getTools();
  const n = pageSel ? moveNeighbor(tools, TOOL_TYPES.filter(ty => tools.some(tl => tl.type === ty)), dir) : null;
  if (n && pageSel) swapTools(pageSel, n.id);
  renderToolPage();
}
/** Alle Werkzeuge für das gewählte Material neu berechnen */
function allClick() {
  const mat = toolSettings.material;
  if (!window.confirm(t("tl.set.allConfirm", { mat: materialName(mat), n: getTools().length }))) return;
  for (const tl of getTools().slice()) {
    const r = calcCutData(tl, mat);
    updateTool(tl.id, { rpm: r.rpm, feedrate: r.feedrate, plungeFeed: r.plungeFeed, stepZ: r.stepZ });
  }
  renderToolPage();
}

function renderTs(page: HTMLElement, withEditor: boolean) {
  const tools = getTools();
  // vorher hatte Rust das Gerüst gezeichnet: neu aufbauen
  if (skel === "rust") { page.innerHTML = ""; skel = ""; }
  if (!page.querySelector(".tlp")) {
    skel = "ts";
    page.innerHTML = `
      <div class="tlp">
        <div class="tlp-left">
          <div class="tlp-head">
            <button id="tp-new" class="btn-primary">＋ ${esc(t("tl.new"))}</button>
            <button id="tp-dup" class="btn-secondary" data-tip="${esc(t("tl.dupTip"))}">⧉</button>
            <button id="tp-up" class="btn-secondary" data-tip="${esc(t("tl.upTip"))}">▲</button>
            <button id="tp-down" class="btn-secondary" data-tip="${esc(t("tl.downTip"))}">▼</button>
          </div>
          <div id="tp-chips" class="tlp-chips"></div>
          <input id="tp-search" class="tlp-search" type="search" placeholder="${esc(t("tl.searchPh"))}">
          <div id="tp-list" class="tlp-list"></div>
          <div class="tlp-settings">
            <h4>⚙️ ${esc(t("tl.settings"))}</h4>
            <label class="te-row" data-tip="${esc(t("tl.set.maxRpmTip"))}"><span>${esc(t("tl.set.maxRpm"))}</span><span class="dlg-num"><input id="tps-maxrpm" type="number" min="100" step="1000"><em>${esc(t("unit.rpm"))}</em></span></label>
            <label class="te-row" data-tip="${esc(t("tl.set.minRpmTip"))}"><span>${esc(t("tl.set.minRpm"))}</span><span class="dlg-num"><input id="tps-minrpm" type="number" min="0" step="1000"><em>${esc(t("unit.rpm"))}</em></span></label>
            <label class="te-row" data-tip="${esc(t("tl.set.maxFeedTip"))}"><span>${esc(t("tl.set.maxFeed"))}</span><span class="dlg-num"><input id="tps-maxfeed" type="number" min="10" step="100"><em>mm/min</em></span></label>
            <label class="te-row" data-tip="${esc(t("tl.set.spindleTip"))}"><span>${esc(t("tl.set.spindle"))}</span><span class="dlg-num"><input id="tps-spindle" type="number" min="0" step="50"><em>W</em></span></label>
            <label class="te-row" data-tip="${esc(t("tl.set.rigidTip"))}"><span>${esc(t("tl.set.rigid"))}</span><select id="tps-rigid">${RIGIDITIES.map(r => `<option value="${r}">${esc(t("tl.rigid." + r))}</option>`).join("")}</select></label>
            <label class="te-row" data-tip="${esc(t("tl.set.routerTip"))}"><span>${esc(t("tl.set.router"))}</span><select id="tps-router">${ROUTER_MODELS.map(r => `<option value="${r}">${esc(t("tl.router." + r))}</option>`).join("")}</select></label>
            <label class="te-row" id="tps-dial-row" data-tip="${esc(t("tl.set.dialTip"))}"><span>${esc(t("tl.set.dial"))}</span><input id="tps-dial" type="text" maxlength="120" placeholder="10000, 12000, 17000 …"></label>
            <label class="te-row"><span>${esc(t("tl.set.material"))}</span><span class="tps-matrow"><select id="tps-mat"></select>
              <button id="tps-matdb" class="btn-secondary btn-icon" type="button" data-tip="${esc(t("matdb.btnTip"))}">📚</button></span></label>
            <button id="tps-all" class="btn-secondary" data-tip="${esc(t("tl.set.allTip"))}">🧮 ${esc(t("tl.set.all"))}</button>
            <div class="tool-scope">${esc(t("tl.set.hint"))}</div>
          </div>
        </div>
        <div class="tlp-right">
          <div class="tlp-edit-head" id="tp-edit-head"></div>
          <div id="tp-editor"></div>
        </div>
      </div>`;
    bindPage(page);
  }

  // Arten in der Bibliothek (Reihenfolge wie die Bild-Knöpfe im Editor)
  const types = TOOL_TYPES.filter(ty => tools.some(tl => tl.type === ty));
  if (typeFilter !== "all" && !types.includes(typeFilter)) setTypeFilter("all");
  const chips = page.querySelector("#tp-chips") as HTMLElement;
  const chip = (f: ToolType | "all", label: string, n: number, ico = "") =>
    `<button type="button" class="tlp-chip${typeFilter === f ? " on" : ""}" data-filter="${f}"${f === "all" ? "" : ` data-tip="${esc(t("tl.filterTip"))}"`}>${ico}<span>${esc(label)}</span><em>${n}</em></button>`;
  chips.innerHTML = types.length > 1 ? chip("all", t("tl.filterAll"), tools.length)
    + types.map(ty => chip(ty, t("tl.type." + ty), tools.filter(tl => tl.type === ty).length, toolIconSvg(typeGeom(ty), 10, 20))).join("") : "";
  chips.style.display = types.length > 1 ? "" : "none";

  // Liste
  const { vis, grouped } = visibleTools(tools, types);
  const list = page.querySelector("#tp-list") as HTMLElement;
  const item = (tl: MillingTool) => {
    const sel = !pageNew && tl.id === pageSel;
    const def = activeTool?.id === tl.id;
    return `
      <div class="tlp-item${sel ? " sel" : ""}" data-id="${tl.id}">
        <div class="tlp-ico">${toolIconSvg(tl, 22, 44, toolColor(tl))}</div>
        <div class="tlp-txt">
          <div class="tlp-name"><b style="color:${toolColor(tl)}">T${toolNumber(tl)}</b> ${esc(tl.name)}</div>
          <div class="tlp-info">${esc(toolTypeName(tl))} · ${fmtDia(tl.diameter)}${tl.wearOffset && !CONE_TYPES.includes(tl.type) && tl.type !== "taper" ? ` (${esc(t("tl.wearInfo", { d: fmt(cutDiameter(tl)) }))})` : ""} · ${esc(t("tl.flutesN", { n: tl.flutes }))}${tl.type === "threadmill" ? ` · ${esc(tl.threadSingle ? t("tl.single") : `P${fmt(tl.pitch || 1)}`)}` : ""}${tl.coating && tl.coating !== "none" ? ` · ${COATING_LABEL[tl.coating]}` : ""} · S${tl.rpm} · ${isInch() ? fmtFeed(tl.feedrate) : "F" + tl.feedrate}</div>
        </div>
        <button class="tlp-star${def ? " on" : ""}" data-act="default" data-tip="${esc(t(def ? "tl.isDefault" : "tl.makeDefault"))}">${def ? "★" : "☆"}</button>
      </div>`;
  };
  // Gruppen auf-/zuklappbar; beim Suchen immer offen, damit man die Treffer sieht
  const body = grouped ? types.map(ty => {
    const g = vis.filter(tl => tl.type === ty);
    if (!g.length) return "";
    const open = !!search.trim() || !closedGroups.has(ty);
    return `<div class="tlp-group${open ? "" : " closed"}" data-group="${ty}" data-tip="${esc(t("tl.groupTip"))}">
        <span class="tlp-caret">${open ? "▾" : "▸"}</span>${toolIconSvg(typeGeom(ty), 10, 20)}<span>${esc(t("tl.type." + ty))}</span><em>${g.length}</em></div>`
      + (open ? g.map(item).join("") : "");
  }).join("") : vis.map(item).join("");
  list.innerHTML = (body || `<div class="tlp-empty">${esc(t("tl.noMatch"))}</div>`) + (pageNew ? `<div class="tlp-item sel tlp-newitem"><div class="tlp-txt"><div class="tlp-name">＋ ${esc(t("tool.newTitle"))}</div></div></div>` : "");

  // Einstellungen
  const setv = (id: string, v: string) => { const e = page.querySelector("#" + id) as HTMLInputElement; if (e && document.activeElement !== e) e.value = v; };
  setv("tps-maxrpm", String(toolSettings.maxRpm)); setv("tps-minrpm", String(toolSettings.minRpm));
  // Material-Liste neu (die Datenbank kann sich geändert haben)
  const matSel = page.querySelector("#tps-mat") as HTMLSelectElement | null;
  if (matSel && document.activeElement !== matSel) {
    matSel.innerHTML = MATERIALS.map(m => `<option value="${esc(m.id)}">${esc(materialName(m.id))}</option>`).join("");
  }
  setv("tps-maxfeed", String(toolSettings.maxFeed)); setv("tps-spindle", String(toolSettings.spindleW)); setv("tps-mat", toolSettings.material);
  setv("tps-rigid", toolSettings.rigid); setv("tps-router", toolSettings.router); setv("tps-dial", toolSettings.dial);
  const dialRow = page.querySelector("#tps-dial-row") as HTMLElement | null;
  if (dialRow) dialRow.style.display = toolSettings.router === "own" ? "" : "none";
  (page.querySelector("#tp-dup") as HTMLButtonElement).disabled = pageNew || !pageSel;
  (page.querySelector("#tp-up") as HTMLButtonElement).disabled = pageNew || !moveNeighbor(tools, types, -1);
  (page.querySelector("#tp-down") as HTMLButtonElement).disabled = pageNew || !moveNeighbor(tools, types, 1);

  if (!withEditor) return;
  const tool = pageNew ? null : getTool(pageSel);
  const head = page.querySelector("#tp-edit-head") as HTMLElement;
  head.innerHTML = tool
    ? `<h3>🛠️ <b style="color:${toolColor(tool)}">T${toolNumber(tool)}</b> ${esc(tool.name)}</h3>`
    : `<h3>🛠️ ${esc(t("tool.newTitle"))}</h3>`;
  const ed = mountEditor(page.querySelector("#tp-editor") as HTMLElement, "tp-", tool, pageHandlers(tool));
  if (pageNew) setTimeout(() => ed.focusName(), 0);
}

function bindPage(page: HTMLElement) {
  page.querySelector("#tp-chips")!.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest(".tlp-chip") as HTMLElement | null;
    if (!b) return;
    chipClick(b.dataset.filter as ToolType | "all");
  });
  page.querySelector("#tp-search")!.addEventListener("input", (e) => {
    search = (e.target as HTMLInputElement).value;
    renderToolPage(false);
  });
  page.querySelector("#tp-list")!.addEventListener("click", (e) => {
    const grp = (e.target as HTMLElement).closest(".tlp-group") as HTMLElement | null;
    if (grp) { groupClick(grp.dataset.group!); return; }
    const item = (e.target as HTMLElement).closest(".tlp-item[data-id]") as HTMLElement | null;
    if (!item) return;
    const id = item.dataset.id!;
    if ((e.target as HTMLElement).closest("[data-act=default]")) { setActiveTool(id); return; }
    pageSel = id; pageNew = false;
    renderToolPage();
  });
  page.querySelector("#tp-new")!.addEventListener("click", () => { pageNew = true; renderToolPage(); });
  page.querySelector("#tp-dup")!.addEventListener("click", dupClick);
  page.querySelector("#tp-up")!.addEventListener("click", () => moveClick(-1));
  page.querySelector("#tp-down")!.addEventListener("click", () => moveClick(1));
  const bind = (id: string, key: "maxRpm" | "minRpm" | "maxFeed" | "spindleW" | "material" | "rigid" | "router" | "dial") => {
    const el = page.querySelector("#" + id) as HTMLInputElement;
    el.addEventListener("change", () => setToolSettings({ [key]: ["material", "rigid", "router", "dial"].includes(key) ? el.value : parseFloat(el.value) } as any));
  };
  page.querySelector("#tps-matdb")?.addEventListener("click", () => openMaterialDb());
  bind("tps-maxrpm", "maxRpm"); bind("tps-minrpm", "minRpm"); bind("tps-maxfeed", "maxFeed"); bind("tps-spindle", "spindleW"); bind("tps-mat", "material");
  bind("tps-rigid", "rigid"); bind("tps-router", "router"); bind("tps-dial", "dial");
  // Wählrad-Anzeige im offenen Werkzeug gleich mitziehen
  for (const id of ["tps-router", "tps-dial"]) page.querySelector("#" + id)!.addEventListener("change", () => page.querySelector('#tp-editor input[id$="rpm"]')?.dispatchEvent(new Event("input")));
  page.querySelector("#tps-dial")!.addEventListener("change", e => { const i = e.target as HTMLInputElement; i.classList.toggle("dlg-invalid", !parseDial(i.value)); });
  // Alle Werkzeuge für das gewählte Material neu berechnen
  page.querySelector("#tps-all")!.addEventListener("click", allClick);
}
