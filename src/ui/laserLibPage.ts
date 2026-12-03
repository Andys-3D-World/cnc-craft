/**
 * REITER "LASER-BIBLIOTHEK" (im Laser-Modus anstelle der Fräswerkzeuge)
 *
 * Aufbau wie die Werkzeug-Bibliothek der Fräse:
 *   links  – Liste der Laser-Ebenen (Farbe, Name, Kurzinfo, ★ = Standard-Ebene),
 *            ＋ neu, ⧉ kopieren, ▲▼ Reihenfolge (= Laser-Reihenfolge), Laser-Einstellungen
 *   rechts – Editor mit Vorschau (Linie / Füllen mit Linienabstand und Winkel),
 *            Leistung, Geschwindigkeit, Durchgänge, Luft, Material + Dicke, Notiz
 * Die Daten liegen in laserLayers.ts – dieselben Ebenen wie rechts im CAM-Bereich.
 */
import { t } from "../i18n/i18n";
import { formatScanText, parseScanText } from "../scanOffset";
import {
  LaserLayer, LaserMode, LAYER_COLORS, LAYERS_CHANGED, getLayers, getLayer, addLayer, updateLayer, removeLayer,
  duplicateLayer, moveLayer, activeLayer, setActiveLayer, layerInfo, laserSettings, setLaserSettings, FILL_KINDS, type FillKind
} from "../laserLayers";
import { openLaserPresetDialog } from "./laserPresetDialog";
import { fmtLenShort, unitName } from "../units";

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}
const f2 = (v: number) => String(Math.round(v * 100) / 100);

/** Vorschläge für das Material-Feld (frei überschreibbar) */
const MAT_SUGGEST = ["plywood", "hardwood", "mdf", "acrylic", "cardboard", "paper", "leather", "cork", "felt", "slate", "glass", "anodized", "steel"];

const MODES: LaserMode[] = ["line", "fill", "fill+line"];

// ---------------------------------------------------------------------
// Vorschau-Bild
// ---------------------------------------------------------------------

/** Kleines Bild: Form mit Loch, je nach Art umrandet und/oder schraffiert */
export function laserPreviewSvg(l: Pick<LaserLayer, "color" | "mode" | "interval" | "angle" | "power" | "passes" | "air"> & { fillKind?: FillKind }, size = 200): string {
  const fill = l.mode !== "line", line = l.mode !== "fill";
  // Linienabstand übertrieben groß zeigen, sonst sieht man nichts
  const gap = Math.max(3.5, Math.min(16, l.interval * 45));
  const op = (0.35 + 0.65 * Math.max(0, Math.min(100, l.power)) / 100).toFixed(2);
  const path = "M40 45 h120 a14 14 0 0 1 14 14 v82 a14 14 0 0 1 -14 14 h-120 a14 14 0 0 1 -14 -14 v-82 a14 14 0 0 1 14 -14 z M100 74 a26 26 0 1 0 0.01 0 z";
  let hatch = "";
  if (fill) {
    const lines: string[] = [];
    for (let y = -150; y <= 150; y += gap) lines.push(`<line x1="-150" y1="${y.toFixed(2)}" x2="150" y2="${y.toFixed(2)}"/>`);
    const g = (a: number) => `<g transform="translate(100 100) rotate(${a})" stroke="${l.color}" stroke-width="1.6" opacity="${op}">${lines.join("")}</g>`;
    // Ringe: nur angedeutet (Kreise um das Loch und Rechtecke an der Wand reichen fürs Bild)
    const rings = () => { let o = ""; for (let r = 26 + gap; r < 120; r += gap) o += `<circle cx="100" cy="100" r="${r.toFixed(1)}"/>`; return `<g fill="none" stroke="${l.color}" stroke-width="1.6" opacity="${op}">${o}</g>`; };
    hatch = `<g clip-path="url(#llp-clip)">${l.fillKind === "rings" ? rings() : g(-l.angle) + (l.fillKind === "cross" ? g(90 - l.angle) : "")}</g>`;
  }
  const outline = line ? `<path d="${path}" fill="none" fill-rule="evenodd" stroke="${l.color}" stroke-width="2.4" opacity="${op}"/>` : "";
  const badges = [
    l.passes > 1 ? `<g transform="translate(150 12)"><rect width="40" height="20" rx="10" fill="rgba(255,255,255,0.12)"/><text x="20" y="14.5" text-anchor="middle">${l.passes}×</text></g>` : "",
    l.air ? `<g transform="translate(10 12)"><rect width="40" height="20" rx="10" fill="rgba(80,170,255,0.18)"/><text x="20" y="14.5" text-anchor="middle">💨</text></g>` : ""
  ].join("");
  return `<svg class="llp-svg" viewBox="0 0 200 200" width="${size}" height="${size}" xmlns="http://www.w3.org/2000/svg">
    <defs><clipPath id="llp-clip"><path d="${path}" clip-rule="evenodd"/></clipPath></defs>
    <rect x="1" y="1" width="198" height="198" rx="12" fill="#121218" stroke="rgba(255,255,255,0.08)"/>
    ${hatch}${outline}
    <g class="llp-badge" font-size="11" fill="#ddd">${badges}</g>
  </svg>`;
}

/** Kleines Symbol für die Liste */
function swatch(l: LaserLayer): string {
  return `<span class="llp-swatch" style="background:${l.color}">${l.mode === "line" ? "" : l.mode === "fill" ? "▦" : "▣"}</span>`;
}

function infoLine(l: LaserLayer): string {
  const mat = [l.thickness > 0 ? `${fmtLenShort(l.thickness, 2)} ${unitName()}` : "", l.material].filter(Boolean).join(" ");
  return layerInfo(l) + (mat ? ` · ${mat}` : "");
}

// ---------------------------------------------------------------------
// Seite
// ---------------------------------------------------------------------

let sel: string | null = null;
let isNew = false;

export function initLaserLibPage() {
  window.addEventListener(LAYERS_CHANGED, () => renderLaserLibPage(false));
  renderLaserLibPage();
}

/** Sprache gewechselt: komplett neu aufbauen */
export function rebuildLaserLibPage() {
  const page = document.getElementById("laser-lib-page");
  if (page) page.innerHTML = "";
  renderLaserLibPage();
}

export function renderLaserLibPage(withEditor = true) {
  const page = document.getElementById("laser-lib-page");
  if (!page) return;
  const layers = getLayers();
  if (!isNew && (!sel || !getLayer(sel))) sel = activeLayer?.id || layers[0]?.id || null;

  if (!page.querySelector(".tlp")) {
    page.innerHTML = `
      <div class="tlp">
        <div class="tlp-left">
          <div class="tlp-head">
            <button id="lp-new" class="btn-primary">＋ ${esc(t("llib.new"))}</button>
            <button id="lp-dup" class="btn-secondary" data-tip="${esc(t("llib.dupTip"))}">⧉</button>
            <button id="lp-up" class="btn-secondary" data-tip="${esc(t("llib.upTip"))}">▲</button>
            <button id="lp-down" class="btn-secondary" data-tip="${esc(t("llib.downTip"))}">▼</button>
          </div>
          <button id="lp-presets" class="btn-secondary" style="width:100%;margin:4px 0;" data-tip="${esc(t("llib.pre.tip"))}">📋 ${esc(t("llib.pre.button"))}</button>
          <div id="lp-list" class="tlp-list"></div>
          <div class="tlp-settings">
            <h4>⚙️ ${esc(t("laser.settings"))}</h4>
            <label class="te-row" data-tip="${esc(t("laser.sMaxTip"))}"><span>${esc(t("laser.sMax"))}</span><span class="dlg-num"><input id="lps-smax" type="number" min="1" step="1"><em>S</em></span></label>
            <label class="te-row" data-tip="${esc(t("laser.dynamicTip"))}"><span>${esc(t("laser.dynamic"))}</span><input id="lps-dyn" type="checkbox" style="width:auto;"></label>
            <div id="lps-corner-box">
              <label class="te-row" data-tip="${esc(t("laser.cornerTip"))}"><span>${esc(t("laser.corner"))}</span><input id="lps-corner" type="checkbox" style="width:auto;"></label>
              <div id="lps-corner-vals">
                <label class="te-row" data-tip="${esc(t("laser.cornerAccelTip"))}"><span>${esc(t("laser.cornerAccel"))}</span><span class="dlg-num"><input id="lps-cacc" type="number" min="50" step="100"><em>mm/s²</em></span></label>
                <label class="te-row" data-tip="${esc(t("laser.cornerMinTip"))}"><span>${esc(t("laser.cornerMin"))}</span><span class="dlg-num"><input id="lps-cmin" type="number" min="0" max="100" step="5"><em>%</em></span></label>
              </div>
            </div>
            <label class="te-row" data-tip="${esc(t("laser.kerfTip"))}"><span>${esc(t("laser.kerf"))}</span><span class="dlg-num"><input id="lps-kerf" type="number" min="0" max="2" step="0.01"><em>mm</em></span></label>
            <label class="te-row" data-tip="${esc(t("laser.scanTip"))}"><span>${esc(t("laser.scan"))}</span><input id="lps-scan" type="text" placeholder="1000:0.05, 3000:0.1" style="width:130px;"></label>
            <div class="tool-scope">${esc(t("llib.orderHint"))}</div>
          </div>
        </div>
        <div class="tlp-right">
          <div class="tlp-edit-head" id="lp-edit-head"></div>
          <div id="lp-editor"></div>
        </div>
      </div>`;
    bindPage(page);
  }

  const list = page.querySelector("#lp-list") as HTMLElement;
  list.innerHTML = layers.map((l, i) => {
    const s = !isNew && l.id === sel;
    const def = activeLayer?.id === l.id;
    return `
      <div class="tlp-item${s ? " sel" : ""}" data-id="${l.id}">
        <div class="tlp-ico">${swatch(l)}</div>
        <div class="tlp-txt">
          <div class="tlp-name"><b class="llp-no">${i + 1}</b> ${esc(l.name)}</div>
          <div class="tlp-info">${esc(infoLine(l))}</div>
        </div>
        <button class="tlp-star${def ? " on" : ""}" data-act="default" data-tip="${esc(t(def ? "llib.isDefault" : "llib.makeDefault"))}">${def ? "★" : "☆"}</button>
      </div>`;
  }).join("") + (isNew ? `<div class="tlp-item sel tlp-newitem"><div class="tlp-txt"><div class="tlp-name">＋ ${esc(t("laser.newTitle"))}</div></div></div>` : "");

  const setv = (id: string, v: string) => { const e = page.querySelector("#" + id) as HTMLInputElement; if (e && document.activeElement !== e) e.value = v; };
  setv("lps-smax", String(laserSettings.sMax));
  (page.querySelector("#lps-dyn") as HTMLInputElement).checked = laserSettings.dynamic;
  // Ecken-Leistung nur ohne M4 (mit M4 regelt das Board selbst)
  (page.querySelector("#lps-corner-box") as HTMLElement).style.display = laserSettings.dynamic ? "none" : "";
  (page.querySelector("#lps-corner") as HTMLInputElement).checked = laserSettings.cornerPower;
  (page.querySelector("#lps-corner-vals") as HTMLElement).style.display = laserSettings.cornerPower ? "" : "none";
  setv("lps-kerf", String(laserSettings.kerf)); setv("lps-scan", formatScanText(laserSettings.scanOffsets));
  setv("lps-cacc", String(laserSettings.cornerAccel)); setv("lps-cmin", String(laserSettings.cornerMin));
  (page.querySelector("#lp-dup") as HTMLButtonElement).disabled = isNew || !sel;
  (page.querySelector("#lp-up") as HTMLButtonElement).disabled = isNew || layers[0]?.id === sel;
  (page.querySelector("#lp-down") as HTMLButtonElement).disabled = isNew || layers[layers.length - 1]?.id === sel;

  if (!withEditor) return;
  const layer = isNew ? null : getLayer(sel);
  const head = page.querySelector("#lp-edit-head") as HTMLElement;
  head.innerHTML = layer
    ? `<h3>🔦 ${swatch(layer)} ${esc(layer.name)}</h3>`
    : `<h3>🔦 ${esc(t("laser.newTitle"))}</h3>`;
  mountEditor(page.querySelector("#lp-editor") as HTMLElement, layer);
}

function bindPage(page: HTMLElement) {
  page.querySelector("#lp-list")!.addEventListener("click", (e) => {
    const item = (e.target as HTMLElement).closest(".tlp-item[data-id]") as HTMLElement | null;
    if (!item) return;
    const id = item.dataset.id!;
    if ((e.target as HTMLElement).closest("[data-act=default]")) { setActiveLayer(id); return; }
    sel = id; isNew = false;
    renderLaserLibPage();
  });
  page.querySelector("#lp-new")!.addEventListener("click", () => { isNew = true; renderLaserLibPage(); });
  page.querySelector("#lp-dup")!.addEventListener("click", () => {
    if (!sel) return;
    const c = duplicateLayer(sel);
    if (c) { sel = c.id; renderLaserLibPage(); }
  });
  page.querySelector("#lp-presets")!.addEventListener("click", () => openLaserPresetDialog(id => { sel = id; isNew = false; renderLaserLibPage(); }));
  page.querySelector("#lp-up")!.addEventListener("click", () => { if (sel) moveLayer(sel, -1); });
  page.querySelector("#lp-down")!.addEventListener("click", () => { if (sel) moveLayer(sel, 1); });
  const smax = page.querySelector("#lps-smax") as HTMLInputElement;
  smax.addEventListener("change", () => { setLaserSettings({ sMax: parseFloat(smax.value) }); smax.value = String(laserSettings.sMax); });
  const dyn = page.querySelector("#lps-dyn") as HTMLInputElement;
  dyn.addEventListener("change", () => setLaserSettings({ dynamic: dyn.checked }));
  const corner = page.querySelector("#lps-corner") as HTMLInputElement;
  corner.addEventListener("change", () => setLaserSettings({ cornerPower: corner.checked }));
  const cacc = page.querySelector("#lps-cacc") as HTMLInputElement, cmin = page.querySelector("#lps-cmin") as HTMLInputElement;
  cacc.addEventListener("change", () => setLaserSettings({ cornerAccel: parseFloat(cacc.value) }));
  cmin.addEventListener("change", () => setLaserSettings({ cornerMin: parseFloat(cmin.value) }));
  const kerf = page.querySelector("#lps-kerf") as HTMLInputElement, scan = page.querySelector("#lps-scan") as HTMLInputElement;
  kerf.addEventListener("change", () => { setLaserSettings({ kerf: parseFloat(kerf.value) }); kerf.value = String(laserSettings.kerf); });
  scan.addEventListener("change", () => { setLaserSettings({ scanOffsets: parseScanText(scan.value) }); scan.value = formatScanText(laserSettings.scanOffsets); });
}

// ---------------------------------------------------------------------
// Editor
// ---------------------------------------------------------------------

function mountEditor(root: HTMLElement, layer: LaserLayer | null) {
  const used = new Set(getLayers().map(l => l.color));
  const src: LaserLayer = layer ? { ...layer } : {
    id: "", name: "", color: LAYER_COLORS.find(c => !used.has(c)) || LAYER_COLORS[0], mode: "line",
    power: 50, speed: 1000, fillPower: 50, fillSpeed: 1000, passes: 1, interval: 0.1, angle: 0, fillKind: "lines", air: false, leadIn: 0, overcut: 0, zStep: 0, material: "", thickness: 0, notes: ""
  };
  const num = (key: string, id: string, value: number, step: string, unit: string, cls = "", tipKey = "", min = "0") => `
    <label class="te-row ${cls}" ${tipKey ? `data-tip="${esc(t(tipKey))}"` : ""}><span>${esc(t(key))}</span>
      <span class="dlg-num"><input id="lp-${id}" type="number" value="${value}" min="${min}" step="${step}"><em>${unit}</em></span></label>`;
  const modeBtns = MODES.map(m => `
    <button type="button" class="te-type llp-mode${m === src.mode ? " active" : ""}" data-mode="${m}" data-tip="${esc(t("llib.modeTip." + m))}">
      ${laserPreviewSvg({ color: "#c9c9d6", mode: m, interval: 0.22, angle: 45, power: 100, passes: 1, air: false }, 40)}<span>${esc(t("laser.mode." + m))}</span></button>`).join("");
  root.innerHTML = `
    <div class="te">
      <label class="te-row te-name"><span>${esc(t("laser.name"))}</span>
        <input id="lp-name" type="text" value="${esc(src.name)}" placeholder="${esc(t("llib.namePh"))}"></label>
      <div class="te-main">
        <div class="te-preview">
          <div id="lp-preview"></div>
          <div class="te-end-label" id="lp-prevlabel"></div>
        </div>
        <div class="te-fields">
          <fieldset><legend>${esc(t("llib.layer"))}</legend>
            <div class="te-row"><span>${esc(t("laser.color"))}</span>
              <span class="ll-colors llp-colors">${LAYER_COLORS.map(c => `<button type="button" class="ll-color${c === src.color ? " active" : ""}" data-color="${c}" style="background:${c}"></button>`).join("")}</span></div>
            <div class="llp-modes">${modeBtns}</div>
          </fieldset>
          <fieldset><legend>${esc(t("llib.laser"))}</legend>
            <div class="te-calc-res llp-both">${esc(t("llib.bothHint"))}</div>
            ${num("laser.power", "power", src.power, "1", "%", "", "llib.powerTip")}
            <input id="lp-power-range" class="llp-range" type="range" min="0" max="100" step="1" value="${src.power}">
            ${num("laser.speed", "speed", src.speed, "100", "mm/min")}
            ${num("laser.passes", "passes", src.passes, "1", "×", "", "llib.passesTip", "1")}
            <label class="te-row"><span>${esc(t("laser.air"))}</span><input id="lp-air" type="checkbox" ${src.air ? "checked" : ""} style="width:auto;"></label>
            ${num("laser.leadIn", "leadin", src.leadIn, "0.5", "mm", "llp-line", "laser.leadInTip")}
            ${num("laser.overcut", "overcut", src.overcut, "0.5", "mm", "llp-line", "laser.overcutTip")}
            ${num("laser.zStep", "zstep", src.zStep, "0.1", "mm", "llp-line", "laser.zStepTip")}
          </fieldset>
          <fieldset class="llp-fill"><legend>${esc(t("llib.fill"))}</legend>
            ${num("laser.fillPower", "fill-power", src.fillPower, "1", "%", "llp-both", "llib.fillPowerTip")}
            ${num("laser.fillSpeed", "fill-speed", src.fillSpeed, "100", "mm/min", "llp-both")}
            ${num("laser.interval", "interval", src.interval, "0.01", "mm", "", "llib.intervalTip")}
            <div class="te-calc-res" id="lp-dpi"></div>
            ${num("laser.angle", "angle", src.angle, "15", "°", "", "", "-180")}
            <label class="te-row" data-tip="${esc(t("laser.fillKindTip"))}"><span>${esc(t("laser.fillKind"))}</span>
              <select id="lp-fillkind">${FILL_KINDS.map(k => `<option value="${k}"${src.fillKind === k ? " selected" : ""}>${esc(t("laser.fillKind." + k))}</option>`).join("")}</select></label>
          </fieldset>
          <fieldset><legend>${esc(t("llib.material"))}</legend>
            <label class="te-row"><span>${esc(t("llib.matName"))}</span>
              <input id="lp-material" type="text" list="lp-matlist" value="${esc(src.material)}" placeholder="${esc(t("llib.matPh"))}" style="width:180px;"></label>
            <datalist id="lp-matlist">${MAT_SUGGEST.map(m => `<option value="${esc(t("llib.mat." + m))}">`).join("")}</datalist>
            ${num("llib.thickness", "thick", src.thickness, "0.5", "mm", "", "llib.thicknessTip")}
          </fieldset>
          <label class="te-row te-notes"><span>${esc(t("tl.notes"))}</span>
            <textarea id="lp-notes" rows="2" placeholder="${esc(t("llib.notesPh"))}">${esc(src.notes || "")}</textarea></label>
        </div>
      </div>
      <div class="dlg-hint">${esc(t("laser.dlgHint"))}</div>
      <div class="dlg-buttons">
        ${layer && getLayers().length > 1 ? `<button id="lp-del" class="btn-secondary dlg-danger" data-tip="${esc(t("llib.deleteTip"))}">🗑</button>` : ""}
        ${!layer ? `<button id="lp-cancel" class="btn-secondary" style="flex:1;">${esc(t("dlg.cancel"))}</button>` : ""}
        <button id="lp-ok" class="btn-primary" style="flex:2;">✔ ${esc(t(layer ? "tool.save" : "tool.create"))}</button>
      </div>
    </div>`;

  const q = <T extends HTMLElement = HTMLInputElement>(id: string) => root.querySelector("#lp-" + id) as T;
  let color = src.color;
  let mode: LaserMode = src.mode;
  const val = (id: string) => parseFloat(q(id).value);

  const refresh = () => {
    const fill = mode !== "line";
    root.querySelectorAll<HTMLElement>(".llp-fill").forEach(e => { e.style.display = fill ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".llp-line").forEach(e => { e.style.display = mode !== "fill" ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".llp-both").forEach(e => { e.style.display = mode === "fill+line" ? "" : "none"; });
    root.querySelectorAll<HTMLElement>(".llp-mode").forEach(b => b.classList.toggle("active", b.dataset.mode === mode));
    const prev = { color, mode, interval: val("interval") || 0.1, angle: val("angle") || 0, power: val("power") || 0, passes: Math.max(1, Math.round(val("passes") || 1)), air: q("air").checked, fillKind: q<HTMLSelectElement>("fillkind").value as FillKind };
    q<HTMLElement>("preview").innerHTML = laserPreviewSvg(prev, 210);
    q<HTMLElement>("prevlabel").textContent = t("laser.info", { mode: t("laser.mode." + mode), p: f2(prev.power), f: f2(val("speed") || 0) })
      + (prev.passes > 1 ? ` · ${prev.passes}×` : "");
    const iv = val("interval");
    q<HTMLElement>("dpi").textContent = iv > 0 ? t("llib.dpi", { dpi: Math.round(25.4 / iv) }) : "";
  };

  root.querySelectorAll<HTMLButtonElement>(".ll-color").forEach(b => b.addEventListener("click", () => {
    color = b.dataset.color!;
    root.querySelectorAll(".ll-color").forEach(x => x.classList.toggle("active", x === b));
    refresh();
  }));
  root.querySelectorAll<HTMLButtonElement>(".llp-mode").forEach(b => b.addEventListener("click", () => { mode = b.dataset.mode as LaserMode; refresh(); }));
  const range = q("power-range");
  range.addEventListener("input", () => { q("power").value = range.value; refresh(); });
  q("power").addEventListener("input", () => { range.value = q("power").value; });
  root.querySelectorAll("input, textarea").forEach(el => el.addEventListener("input", refresh));

  const ok = () => {
    const name = q("name").value.trim();
    if (!name) { q("name").focus(); q("name").classList.add("dlg-invalid"); return; }
    if (!(val("speed") > 0)) { q("speed").focus(); q("speed").classList.add("dlg-invalid"); return; }
    const data: Partial<LaserLayer> = {
      name, color, mode,
      power: val("power"), speed: val("speed"), passes: val("passes"),
      interval: val("interval"), angle: val("angle"), air: q("air").checked, leadIn: val("leadin") || 0,
      overcut: val("overcut") || 0, zStep: val("zstep") || 0, fillKind: q<HTMLSelectElement>("fillkind").value as FillKind,
      fillPower: val("fill-power"), fillSpeed: val("fill-speed"),
      material: q("material").value.trim(), thickness: val("thick") || 0,
      notes: q<HTMLTextAreaElement>("notes").value
    };
    if (layer) { updateLayer(layer.id, data); sel = layer.id; }
    else { const n = addLayer(data); sel = n.id; isNew = false; }
    renderLaserLibPage();
  };
  q<HTMLButtonElement>("ok").onclick = ok;
  const cancel = root.querySelector("#lp-cancel") as HTMLButtonElement | null;
  if (cancel) cancel.onclick = () => { isNew = false; renderLaserLibPage(); };
  const del = root.querySelector("#lp-del") as HTMLButtonElement | null;
  if (del && layer) del.onclick = () => {
    if (!window.confirm(t("laser.confirmDelete", { name: layer.name }))) return;
    sel = null;
    removeLayer(layer.id);
    renderLaserLibPage();
  };
  // Enter speichert – am Editor selbst, nicht am bleibenden Behälter: dort sammelten sich die Horcher früherer Auswahlen,
  // und Enter schrieb die Feldwerte auch in die vorher gewählten Einträge
  (root.firstElementChild as HTMLElement).addEventListener("keydown", (e) => {
    if ((e as KeyboardEvent).key === "Enter" && (e.target as HTMLElement).tagName !== "TEXTAREA") { e.preventDefault(); ok(); }
  });
  refresh();
  if (!layer) setTimeout(() => q("name").focus(), 0);
}
