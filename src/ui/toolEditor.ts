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
import { nowOr } from "../wasm/rustNow";
import { t } from "../i18n/i18n";
import {
  MillingTool, ToolType, Helix, TOOL_TYPES, CONE_TYPES, cutDiameter, materialName, TYPE_DEFAULTS, typeGeom, MATERIALS,
  calcCutData, routerDial, toolSettings, setToolSettings, getTools, getTool, addTool, updateTool, removeTool,
  duplicateTool, swapTools, activeTool, setActiveTool, toolNumber, toolColor, toolTypeName, fmt,
  sanitize, DEFAULT_PLUNGE, DEFAULT_RAMP, TOOLS_CHANGED
} from "../toolLibrary";
import { COATINGS, COATING_LABEL } from "../toolCoating";
import { openMaterialDb } from "./materialDbDialog";
import { cutLoad } from "../cutLoad";
import { checkCalc } from "../calcOpsRust";
import { checkInputs } from "../editor/inputsRust";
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
// Editor (HTML + Logik)
// ---------------------------------------------------------------------

interface EditorHandlers {
  onSave: (data: Partial<MillingTool>) => void;
  onCancel?: () => void;
  onDelete?: () => void;
  compact?: boolean;
  newType?: ToolType;   // neues Werkzeug mit dieser Art beginnen (aktiver Filter)
}

function editorHtml(p: string, src: MillingTool, isNew: boolean, h: EditorHandlers): string {
  const num = (key: string, id: string, value: number, step: string, unit: string, cls = "", tipKey = "") => `
    <label class="te-row ${cls}" ${tipKey ? `data-tip="${esc(t(tipKey))}"` : ""}><span>${esc(t(key))}</span>
      <span class="dlg-num"><input id="${p}${id}" type="number" value="${value}" min="0" step="${step}"><em>${unit}</em></span></label>`;
  const typeBtns = TOOL_TYPES.map(ty => `
    <button type="button" class="te-type${ty === src.type ? " active" : ""}" data-type="${ty}" data-tip="${esc(t("tl.typeTip." + ty))}">
      ${toolIconSvg(typeGeom(ty), 30, 46)}<span>${esc(t("tl.type." + ty))}</span></button>`).join("");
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
  const nt = h.newType || "endmill";
  const src: MillingTool = tool ? { ...tool } : sanitize({
    id: "", name: "", type: nt, ...TYPE_DEFAULTS[nt], stepZ: 1.5, feedrate: 1000, rpm: 15000, plungeFeed: DEFAULT_PLUNGE, rampAngle: DEFAULT_RAMP
  });
  if (isNew) src.name = ""; // sanitize setzt "?" – neues Werkzeug bekommt einen Namensvorschlag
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
    const el = q<HTMLElement>("load"), mat = q<HTMLSelectElement>("mat").value;
    const r = cutLoad(g, mat, calcCutData(g, mat), toolSettings.spindleW, toolSettings.maxRpm);
    el.style.display = r ? "" : "none";
    if (!r) return;
    const n = (v: number, d: number) => (Math.round(v * 10 ** d) / 10 ** d).toLocaleString(undefined, { maximumFractionDigits: d });
    const w = (v: number) => n(v, v < 10 ? 1 : 0);
    el.innerHTML = `<div>${esc(t("load.line", { mat: materialName(mat), fz: n(r.fz, 4), q: n(r.q, 2) }))}</div>`
      + (r.watt ? `<div>${esc(t("load.power", { a: w(r.watt[0]), b: w(r.watt[1]) }))}${r.avail ? ` ${esc(t("load.avail", { w: w(r.avail) }))}` : ""}</div>` : `<div class="te-load-dim">${esc(t("load.noPower"))}</div>`)
      + r.warn.map(x => `<div class="te-load-warn">⚠ ${esc(t("load.warn." + x))}</div>`).join("");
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
    const dial = routerDial(g.rpm), de = q<HTMLElement>("dial");
    de.style.display = dial ? "" : "none";
    if (dial) de.textContent = t(dial.out ? "tl.dialOut." + dial.out : "tl.dialPos", { pos: dial.pos, rpm: dial.rpm });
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
    const r = nowOr("cut_data_check", { job: { op: "calc", tool: read(), materials: MATERIALS, material: mat, st: toolSettings } }, () => calcCutData(read(), mat),
      x => !!x && [x.rpm, x.feedrate, x.plungeFeed, x.stepZ].every(Number.isFinite));
    q("rpm").value = String(r.rpm); q("feed").value = String(r.feedrate);
    q("plunge").value = String(r.plungeFeed); q("stepz").value = String(r.stepZ);
    q<HTMLElement>("calcres").textContent = t("tl.calcRes", { fz: r.fz, z: read().flutes, mat: materialName(mat) })
      + (r.limited ? " " + t("tl.calcLimited") : "");
    if (toolSettings.material !== mat) setToolSettings({ material: mat });
    refresh();
  });

  const ok = () => {
    const name = q("name").value.trim();
    if (!name) { q("name").focus(); q("name").classList.add("dlg-invalid"); return; }
    const dia = val("dia");
    if (!(dia > 0)) { q("dia").focus(); q("dia").classList.add("dlg-invalid"); return; }
    const w = val("wear");
    if (w && !(Math.abs(w) <= Math.min(1, dia / 2))) { const f = q("real").value ? q("real") : q("wear"); f.focus(); f.classList.add("dlg-invalid"); return; }
    const g = read();
    if ((type === "vbit" || type === "chamfer" || type === "taper") && !(g.tipDia < g.diameter)) { q("tip").focus(); q("tip").classList.add("dlg-invalid"); return; }
    if ((CONE_TYPES.includes(type) || type === "threadmill") && !(val("angle") >= 10 && val("angle") <= 170)) { q("angle").focus(); q("angle").classList.add("dlg-invalid"); return; }
    if (type === "taper" && !(val("angle") >= 1 && val("angle") <= 60)) { q("angle").focus(); q("angle").classList.add("dlg-invalid"); return; }
    if (type === "threadmill" && !(val("pitch") >= 0.2 && val("pitch") <= 10)) { q("pitch").focus(); q("pitch").classList.add("dlg-invalid"); return; }
    // the load shown for this tool, the same in Rust (calcops.rs) in the background; the display stays the TypeScript one
    { const mat = q<HTMLSelectElement>("mat").value, rec = calcCutData(g, mat);
      checkCalc({ op: "cutLoad", tool: { type: g.type, diameter: g.diameter, flutes: g.flutes, fluteLen: g.fluteLen, rpm: g.rpm, feedrate: g.feedrate, stepZ: g.stepZ },
        material: mat, rec: { fz: rec.fz, stepZ: rec.stepZ }, spindleW: toolSettings.spindleW, maxRpm: toolSettings.maxRpm }, cutLoad(g, mat, rec, toolSettings.spindleW, toolSettings.maxRpm)); }
    checkInputs({ op: "dial", model: String(toolSettings.router ?? ""), own: String(toolSettings.dial ?? ""), rpm: g.rpm }, routerDial(g.rpm));
    const data: Partial<MillingTool> = { ...g, name };
    delete (data as any).id;
    h.onSave(data);
  };
  q<HTMLButtonElement>("ok").onclick = ok;
  if (h.onCancel) q<HTMLButtonElement>("cancel").onclick = h.onCancel;
  if (h.onDelete) q<HTMLButtonElement>("del").onclick = h.onDelete;
  root.addEventListener("keydown", (e) => {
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

  if (!page.querySelector(".tlp")) {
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
  const ed = mountEditor(page.querySelector("#tp-editor") as HTMLElement, "tp-", tool, {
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
      if (!window.confirm(t("tool.confirmDelete", { name: tool.name }))) return;
      removeTool(tool.id);
      pageSel = null;
      renderToolPage();
    } : undefined
  });
  if (pageNew) setTimeout(() => ed.focusName(), 0);
}

function bindPage(page: HTMLElement) {
  page.querySelector("#tp-chips")!.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement).closest(".tlp-chip") as HTMLElement | null;
    if (!b) return;
    const f = b.dataset.filter as ToolType | "all";
    setTypeFilter(f);
    // gewähltes Werkzeug passt nicht zum Filter: erstes passendes zeigen; neues Werkzeug bekommt die Art des Filters
    const sel = getTool(pageSel);
    const swap = !pageNew && f !== "all" && sel?.type !== f;
    if (swap) pageSel = getTools().find(tl => tl.type === f)?.id || pageSel;
    renderToolPage(pageNew || swap);
  });
  page.querySelector("#tp-search")!.addEventListener("input", (e) => {
    search = (e.target as HTMLInputElement).value;
    renderToolPage(false);
  });
  page.querySelector("#tp-list")!.addEventListener("click", (e) => {
    const grp = (e.target as HTMLElement).closest(".tlp-group") as HTMLElement | null;
    if (grp) {
      const ty = grp.dataset.group!;
      if (!closedGroups.delete(ty)) closedGroups.add(ty);
      lsSet(CLOSED_KEY, JSON.stringify([...closedGroups]));
      renderToolPage(false);
      return;
    }
    const item = (e.target as HTMLElement).closest(".tlp-item[data-id]") as HTMLElement | null;
    if (!item) return;
    const id = item.dataset.id!;
    if ((e.target as HTMLElement).closest("[data-act=default]")) { setActiveTool(id); return; }
    pageSel = id; pageNew = false;
    renderToolPage();
  });
  page.querySelector("#tp-new")!.addEventListener("click", () => { pageNew = true; renderToolPage(); });
  page.querySelector("#tp-dup")!.addEventListener("click", () => {
    if (!pageSel) return;
    const c = duplicateTool(pageSel);
    if (c) { pageSel = c.id; renderToolPage(); }
  });
  // ▲▼ tauscht mit dem Nachbarn in der sichtbaren Liste (gefiltert/gruppiert: gleiche Art)
  const move = (dir: -1 | 1) => {
    const tools = getTools();
    const n = pageSel ? moveNeighbor(tools, TOOL_TYPES.filter(ty => tools.some(tl => tl.type === ty)), dir) : null;
    if (n && pageSel) swapTools(pageSel, n.id);
    renderToolPage();
  };
  page.querySelector("#tp-up")!.addEventListener("click", () => move(-1));
  page.querySelector("#tp-down")!.addEventListener("click", () => move(1));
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
  page.querySelector("#tps-all")!.addEventListener("click", () => {
    const mat = toolSettings.material;
    if (!window.confirm(t("tl.set.allConfirm", { mat: materialName(mat), n: getTools().length }))) return;
    for (const tl of getTools().slice()) {
      const r = calcCutData(tl, mat);
      updateTool(tl.id, { rpm: r.rpm, feedrate: r.feedrate, plungeFeed: r.plungeFeed, stepZ: r.stepZ });
    }
    renderToolPage();
  });
}
