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
 * Benutzt an zwei Stellen (gezeichnet von src-ui/tooled.rs, Rechnungen hier):
 *   openToolDialog()  – Fenster (aus dem CAM-Bereich: ＋ / ✎)
 *   renderToolPage()  – Reiter "Werkzeuge": Liste links, Editor rechts, Einstellungen
 */
import { parseDial, RIGIDITIES, ROUTER_MODELS } from "../routerDial";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import {
  MillingTool, ToolType, TOOL_TYPES, CONE_TYPES, cutDiameter, materialName, TYPE_DEFAULTS, typeGeom, MATERIALS,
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
// Rechnungen für den Rust-Editor src-ui/tooled.rs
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

/** Feldwerte (Texte) des Rust-Editors → Werkzeug */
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
// Editor
// ---------------------------------------------------------------------

interface EditorHandlers {
  onSave: (data: Partial<MillingTool>) => void;
  onCancel?: () => void;
  /** Rückgabe true = gelöscht (das Rust-Fenster schließt dann) */
  onDelete?: () => void | boolean;
  compact?: boolean;
  newType?: ToolType;   // neues Werkzeug mit dieser Art beginnen (aktiver Filter)
}

// ---------------------------------------------------------------------
// Dialog (aus dem CAM-Bereich)
// ---------------------------------------------------------------------

/**
 * Öffnet den Werkzeug-Dialog. Ohne Werkzeug = neues Werkzeug anlegen.
 * onDone bekommt das gespeicherte Werkzeug (oder null bei Abbruch/Löschen).
 */
export function openToolDialog(tool: MillingTool | null, onDone?: (tool: MillingTool | null) => void) {
  // das Fenster zeichnet Rust (src-ui/tooled.rs)
  void loadRustUi().then(ui => openToolDialogRust(ui, tool, onDone));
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

// ---------------------------------------------------------------------
// Seite "Werkzeuge"
// ---------------------------------------------------------------------

let pageSel: string | null = null;   // gerade bearbeitetes Werkzeug (null = neues)
let pageNew = false;
/** Gerüst schon von Rust gezeichnet (Sprache gewechselt → neu aufbauen) */
let skel: "" | "rust" = "";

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
  // Stand jetzt festhalten, gezeichnet wird nach dem Laden (src-ui/tooled.rs)
  const st = JSON.stringify(rustPageState()), ed = withEditor ? pageEditor() : null;
  void loadRustUi().then(ui => {
    if (skel !== "rust" || !page.querySelector(".tlp")) { ui!.mount_tool_page(page, JSON.stringify(rustTexts()), JSON.stringify({
      rigids: RIGIDITIES.map(r => ({ v: r, label: t("tl.rigid." + r) })), routers: ROUTER_MODELS.map(r => ({ v: r, label: t("tl.router." + r) })),
    }), rustPageHost()); skel = "rust"; }
    ui!.tool_page_state(st);
    if (ed) ui!.tool_page_editor(JSON.stringify({ head: ed.head, edit: ed.data, focus: ed.focus }), ed.host);
  });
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

/** Editor des Reiters: Kopf, Daten und Rechnungen */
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

// Aktionen des Reiters (vom Rust-Reiter gerufen)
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
