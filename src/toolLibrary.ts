/**
 * WERKZEUG-BIBLIOTHEK (nur Fräsen – Laser und Plasma haben eigene Ebenen/Schnitte)
 *
 * Alle Fräser/Werkzeuge werden lokal gespeichert (localStorage). Jede Form kann ein eigenes
 * Werkzeug bekommen (shape.toolId) – wie in Estlcam. Formen ohne eigenes Werkzeug nutzen das
 * "Standard-Werkzeug" (activeTool).
 *
 * Ein Werkzeug hat wie in Estlcam eine Art (Schaftfräser, Kugelfräser, Torusfräser,
 * V-Stichel, Fasenfräser, Senker, Bohrer, Anbohrer, Reibahle, Planfräser, Gewindefräser, konischer Fräser), Schneidenzahl, Spiral-Richtung,
 * Maße (Ø, Schaft, Schneidenlänge, Gesamtlänge, Winkel, Spitze, Eckenradius) und
 * Schnittdaten. Der Schnittdaten-Rechner schlägt Drehzahl, Vorschub und Zustellung vor
 * (Material + Werkzeug + Grenzen der Maschine aus den Werkzeug-Einstellungen).
 * Bedienung (Seite "Werkzeuge" und Dialog): ui/toolEditor.ts, Zeichnung: toolGraphics.ts
 *
 * Bei jeder Änderung wird das Ereignis "cnc-tools-changed" ausgelöst. Darauf hören:
 *   - die Seite "Werkzeuge"
 *   - die Werkzeug-Auswahl im CAM-Bereich (rechte Seite)
 */
import { t } from "./i18n/i18n";
import { ToolType, ToolGeom } from "./toolGraphics";
import { Coating } from "./toolCoating";
import { stamp, noteRemoved, noteOrder, sortByOrder } from "./syncStamp";
import { fmtDia } from "./units";
import { RIGIDITIES, ROUTER_MODELS, type DialPos, type Rigidity, type RouterModel } from "./routerDial";
import { cleanListInRust } from "./layerCutsRust";
import { rustNow, rustOnly } from "./wasm/rustNow";

export type { ToolType, Helix } from "./toolGraphics";
export type ToolMat = "carbide" | "hss";

export interface MillingTool extends ToolGeom {
  id: string;
  name: string;
  stepZ: number;       // Zustellung pro Durchgang in mm
  feedrate: number;    // Vorschub in mm/min
  rpm: number;         // Drehzahl
  plungeFeed?: number; // Eintauch-Vorschub in mm/min (Standard 300)
  rampAngle?: number;  // Eintauchwinkel in ° (Rampe/Schraube), 0 = senkrecht eintauchen
  wearOffset?: number; // Verschleiß-Ausgleich in mm: so viel kleiner schneidet der Fräser als sein Ø (negativ = größer)
  toolMat: ToolMat;    // Schneidstoff: Hartmetall oder HSS
  coating?: Coating;   // Beschichtung (nur Info), "none" = blank
  notes: string;       // Notiz (Bezugsquelle, Material, …)
  updated?: number;    // Werkstatt-Sync: letzte Änderung in ms (0 = vor dem Sync)
  device?: string;     // Werkstatt-Sync: Rechner der letzten Änderung
}

export const TOOL_TYPES: ToolType[] = ["endmill", "ball", "bullnose", "vbit", "chamfer", "countersink", "drill", "spotdrill", "reamer", "facemill", "threadmill", "taper"];
/** Fräser, der beim 3D-Schlichten über eine Kugelspitze läuft (auch konisch) */
export const isBallTip = (tl: { type: ToolType }) => tl.type === "ball" || tl.type === "taper";
/** Ø, der für den Bahnabstand zählt: beim konischen Fräser die Spitze, sonst der Fräser-Ø */
export const stepDia = (tl: { type: ToolType; diameter: number; tipDia: number }) => tl.type === "taper" ? Math.max(0.1, Math.min(tl.tipDia, tl.diameter)) : tl.diameter;

/** Arten mit Kegel-Spitze (Winkel zählt) */
export const CONE_TYPES: ToolType[] = ["vbit", "chamfer", "countersink", "drill", "spotdrill"];

/** Typische Maße je Art – für neue Werkzeuge und die Bilder auf den Art-Knöpfen */
export const TYPE_DEFAULTS: Record<ToolType, Omit<ToolGeom, "type">> = {
  endmill:     { diameter: 3,  shankDia: 3.175, fluteLen: 12, length: 38, flutes: 2, helix: "up",       angle: 0,   tipDia: 0,   cornerR: 0 },
  ball:        { diameter: 3,  shankDia: 3.175, fluteLen: 12, length: 38, flutes: 2, helix: "up",       angle: 0,   tipDia: 0,   cornerR: 0 },
  bullnose:    { diameter: 6,  shankDia: 6,     fluteLen: 15, length: 50, flutes: 4, helix: "up",       angle: 0,   tipDia: 0,   cornerR: 1 },
  vbit:        { diameter: 6,  shankDia: 6,     fluteLen: 0,  length: 40, flutes: 2, helix: "straight", angle: 60,  tipDia: 0.2, cornerR: 0 },
  chamfer:     { diameter: 12, shankDia: 6,     fluteLen: 0,  length: 50, flutes: 2, helix: "straight", angle: 90,  tipDia: 1,   cornerR: 0 },
  countersink: { diameter: 12, shankDia: 6,     fluteLen: 0,  length: 45, flutes: 3, helix: "straight", angle: 90,  tipDia: 0,   cornerR: 0 },
  drill:       { diameter: 3,  shankDia: 3,     fluteLen: 20, length: 61, flutes: 2, helix: "up",       angle: 118, tipDia: 0,   cornerR: 0 },
  spotdrill:   { diameter: 6,  shankDia: 6,     fluteLen: 10, length: 50, flutes: 2, helix: "straight", angle: 90,  tipDia: 0,   cornerR: 0 },
  reamer:      { diameter: 6,  shankDia: 6,     fluteLen: 26, length: 93, flutes: 6, helix: "straight", angle: 0,   tipDia: 0,   cornerR: 0 },
  facemill:    { diameter: 25, shankDia: 8,     fluteLen: 3,  length: 45, flutes: 2, helix: "straight", angle: 0,   tipDia: 0,   cornerR: 0 },
  // Gewindefräser – Einzahn für M8 (Ø6,5, Hals Ø4,7, Schulterlänge 24): schneidet jede Steigung.
  // angle = Flankenwinkel (metrisch 60°), pitch = Steigung (nur mehrzahnige Fräser)
  threadmill:  { diameter: 6.5, shankDia: 8,    fluteLen: 24, length: 60, flutes: 3, helix: "straight", angle: 60,  tipDia: 0,   cornerR: 0, pitch: 1.25, threadSingle: true, neckDia: 4.7 },
  // Konischer Fräser mit Kugelspitze (R0,5): angle = ganzer Kegelwinkel (4° je Seite)
  taper:       { diameter: 3.175, shankDia: 3.175, fluteLen: 0, length: 38, flutes: 2, helix: "up",     angle: 8,   tipDia: 1,   cornerR: 0 }
};

export function typeGeom(type: ToolType): ToolGeom {
  return { type, ...TYPE_DEFAULTS[type] };
}

// ---------------------------------------------------------------------
// Werkzeug-Einstellungen + Schnittdaten-Rechner
// ---------------------------------------------------------------------

export interface ToolSettings {
  minRpm: number;    // kleinste Drehzahl der Spindel (0 = egal)
  maxRpm: number;    // größte Drehzahl der Spindel
  maxFeed: number;   // größter sinnvoller Vorschub der Maschine (mm/min)
  spindleW: number;  // Leistung der Spindel in Watt (0 = unbekannt) – nur für die Belastungs-Anzeige (cutLoad.ts)
  material: string;  // Material, das der Rechner vorschlägt
  rigid: Rigidity;   // Steifigkeit der Maschine („normal“ = Rechner wie bisher)
  router: RouterModel; // Oberfräse mit Wählrad („none“ = Spindel mit S-Wert)
  dial: string;      // eigene Wählrad-Tabelle (nur router = "own")
}
const KEY_SETTINGS = "cnc_craft_tool_settings";
export const toolSettings: ToolSettings = { minRpm: 0, maxRpm: 24000, maxFeed: 3000, spindleW: 0, material: "softwood", rigid: "normal", router: "none", dial: "" };

/**
 * MATERIAL-DATENBANK für den Rechner (Hartmetall-Fräser, Hobby-/Portalfräsen):
 *   vc   Schnittgeschwindigkeit m/min
 *   fzK  Zahnvorschub = fzK × Ø (mm/Zahn), begrenzt auf fzMax
 *   ap   Zustellung = ap × Ø
 * Bewusst vorsichtig – lieber erst langsam und an einem Reststück testen.
 * Eingebaute Materialien lassen sich ändern (und zurücksetzen), eigene dazu anlegen (ui/materialDbDialog.ts).
 * Gespeichert unter KEY_MATERIALS: { edits: { id: Werte }, custom: [eigene Materialien] }.
 */
export interface Material { id: string; vc: number; fzK: number; fzMax: number; ap: number; name?: string; custom?: boolean }
export type MaterialValues = Pick<Material, "vc" | "fzK" | "fzMax" | "ap">;

const BUILTIN_MATERIALS: Material[] = [
  { id: "softwood", vc: 600, fzK: 0.025, fzMax: 0.25, ap: 1.0 },
  { id: "hardwood", vc: 500, fzK: 0.018, fzMax: 0.2, ap: 0.5 },
  { id: "mdf", vc: 600, fzK: 0.022, fzMax: 0.22, ap: 0.75 },
  { id: "plywood", vc: 500, fzK: 0.02, fzMax: 0.2, ap: 0.6 },
  { id: "acrylic", vc: 300, fzK: 0.015, fzMax: 0.15, ap: 0.5 },
  { id: "softplastic", vc: 400, fzK: 0.02, fzMax: 0.2, ap: 0.75 },
  { id: "pom", vc: 300, fzK: 0.02, fzMax: 0.2, ap: 0.75 },
  { id: "hdpe", vc: 400, fzK: 0.025, fzMax: 0.25, ap: 1.0 },
  { id: "foam", vc: 800, fzK: 0.03, fzMax: 0.3, ap: 2.0 },
  { id: "pcb", vc: 200, fzK: 0.008, fzMax: 0.05, ap: 0.3 },
  { id: "alu", vc: 250, fzK: 0.006, fzMax: 0.06, ap: 0.2 },
  { id: "brass", vc: 150, fzK: 0.005, fzMax: 0.05, ap: 0.15 },
  { id: "steel", vc: 80, fzK: 0.003, fzMax: 0.04, ap: 0.1 },
  { id: "copper", vc: 150, fzK: 0.005, fzMax: 0.05, ap: 0.15 },
  { id: "stainless", vc: 50, fzK: 0.0025, fzMax: 0.03, ap: 0.08 },
  { id: "composite", vc: 200, fzK: 0.008, fzMax: 0.08, ap: 0.3 }
];
const KEY_MATERIALS = "cnc_craft_materials";

function readMaterialsData(): any {
  let data: any = {};
  try { data = JSON.parse(localStorage.getItem(KEY_MATERIALS) || "{}") || {}; } catch { /* egal */ }
  return data;
}

/**
 * Material-Liste aus dem gespeicherten Stand { edits, custom } (eingebaute mit Änderungen, eigene dazu) – nur Rust
 * (src-tauri/src/cutdata.rs, op materials). null = keine Antwort
 */
export function materialsFrom(data: any): Material[] | null {
  const r = rustNow<Material[]>("cut_data_check", { job: { op: "materials", data: JSON.parse(JSON.stringify(data ?? null)) } });
  if (!Array.isArray(r) || !r.every(m => typeof m?.id === "string" && [m.vc, m.fzK, m.fzMax, m.ap].every(Number.isFinite))) return null;
  // Felder in der gewohnten Reihenfolge (so bleiben gespeicherte Stände und Vergleiche gleich)
  return r.map(m => ({ id: m.id, ...(m.custom ? { name: m.name, custom: true } : {}), vc: m.vc, fzK: m.fzK, fzMax: m.fzMax, ap: m.ap }));
}

/**
 * Alle Materialien (eingebaut + eigene) – wird an Ort und Stelle geändert, Importe bleiben gültig. Beim Laden der Datei
 * gibt es Rust noch nicht: zuerst die eingebauten, initToolLibrary() liest dann den gespeicherten Stand über Rust
 */
export const MATERIALS: Material[] = BUILTIN_MATERIALS.map(m => ({ ...m }));

/** Gespeicherten Stand über Rust lesen (nach dem Laden des WebAssembly); ohne Antwort bleiben die eingebauten */
function loadMaterials() {
  const list = materialsFrom(readMaterialsData());
  if (list) MATERIALS.splice(0, MATERIALS.length, ...list);
  else console.warn("materials: no answer from Rust (WebAssembly) – only the built-in materials");
}

function saveMaterials() {
  const edits: Record<string, MaterialValues> = {};
  for (const b of BUILTIN_MATERIALS) {
    const m = MATERIALS.find(x => x.id === b.id);
    if (m && materialEdited(m.id)) edits[m.id] = { vc: m.vc, fzK: m.fzK, fzMax: m.fzMax, ap: m.ap };
  }
  const custom = MATERIALS.filter(m => m.custom).map(m => ({ id: m.id, name: m.name, vc: m.vc, fzK: m.fzK, fzMax: m.fzMax, ap: m.ap }));
  try { localStorage.setItem(KEY_MATERIALS, JSON.stringify({ edits, custom })); } catch { /* egal */ }
  if (!MATERIALS.some(m => m.id === toolSettings.material)) toolSettings.material = MATERIALS[0].id;
  window.dispatchEvent(new CustomEvent(TOOLS_CHANGED));
}

/** Anzeigename: eingebaute übersetzt, eigene wie eingegeben (für HTML immer esc()) */
export function materialName(id: string): string {
  const m = MATERIALS.find(x => x.id === id);
  return m?.custom ? (m.name || "?") : t("tl.mat." + id);
}
/** Eingebautes Material mit geänderten Werten? */
export function materialEdited(id: string): boolean {
  const b = BUILTIN_MATERIALS.find(x => x.id === id), m = MATERIALS.find(x => x.id === id);
  return !!b && !!m && (b.vc !== m.vc || b.fzK !== m.fzK || b.fzMax !== m.fzMax || b.ap !== m.ap);
}
export function setMaterial(id: string, v: Partial<MaterialValues> & { name?: string }) {
  const m = MATERIALS.find(x => x.id === id);
  if (!m) return;
  // Werte in sinnvolle Grenzen bringen, ungültige Felder behalten den bisherigen Wert – nur Rust (cutdata.rs, op clean)
  const c = rustNow<MaterialValues>("cut_data_check", { job: { op: "clean", x: JSON.parse(JSON.stringify({ ...m, ...v })), d: [m.vc, m.fzK, m.fzMax, m.ap] } });
  if (!c || ![c.vc, c.fzK, c.fzMax, c.ap].every(Number.isFinite)) { console.warn("materials: no answer from Rust (WebAssembly) – values not changed"); return; }
  Object.assign(m, c);
  if (m.custom && typeof v.name === "string") m.name = v.name.trim().slice(0, 60) || m.name;
  saveMaterials();
}
export function resetMaterial(id: string) {
  const b = BUILTIN_MATERIALS.find(x => x.id === id), m = MATERIALS.find(x => x.id === id);
  if (b && m) { Object.assign(m, { vc: b.vc, fzK: b.fzK, fzMax: b.fzMax, ap: b.ap }); saveMaterials(); }
}
/** Neues eigenes Material (Werte von `from` übernommen) – Rückgabe: Kennung */
export function addMaterial(name: string, from: string): string {
  const src = MATERIALS.find(x => x.id === from) || MATERIALS[0];
  const id = "c_" + Date.now().toString(36) + Math.random().toString(36).slice(2, 5);
  MATERIALS.push({ id, name: name.trim().slice(0, 60) || "?", custom: true, vc: src.vc, fzK: src.fzK, fzMax: src.fzMax, ap: src.ap });
  saveMaterials();
  return id;
}
export function removeMaterial(id: string) {
  const i = MATERIALS.findIndex(x => x.id === id && x.custom);
  if (i >= 0) { MATERIALS.splice(i, 1); saveMaterials(); }
}

export interface CutData { rpm: number; feedrate: number; plungeFeed: number; stepZ: number; fz: number; limited: boolean }

/** Schnittdaten-Vorschlag für ein Werkzeug in einem Material – nur Rust (cutdata.rs, als WebAssembly) */
export function calcCutData(tool: ToolGeom & { toolMat?: ToolMat }, materialId: string, st: ToolSettings = toolSettings): CutData {
  const job = JSON.parse(JSON.stringify({ op: "calc", tool, materials: MATERIALS, material: materialId, st: { minRpm: st.minRpm, maxRpm: st.maxRpm, maxFeed: st.maxFeed, rigid: st.rigid } }));
  return rustOnly<CutData>("cut_data_check", { job }, "calcCutData", (x: unknown) => x,
    (x: any) => !!x && [x.rpm, x.feedrate, x.plungeFeed, x.stepZ, x.fz].every(Number.isFinite) && typeof x.limited === "boolean");
}

export function setToolSettings(s: Partial<ToolSettings>) {
  const num = (v: any, d: number, min: number, max: number) => (Number.isFinite(+v) ? Math.min(max, Math.max(min, +v)) : d);
  if (s.minRpm !== undefined) toolSettings.minRpm = num(s.minRpm, toolSettings.minRpm, 0, 100000);
  if (s.maxRpm !== undefined) toolSettings.maxRpm = num(s.maxRpm, toolSettings.maxRpm, 100, 100000);
  if (s.maxFeed !== undefined) toolSettings.maxFeed = num(s.maxFeed, toolSettings.maxFeed, 10, 100000);
  if (s.spindleW !== undefined) toolSettings.spindleW = num(s.spindleW, toolSettings.spindleW, 0, 30000);
  if (s.rigid !== undefined && RIGIDITIES.includes(s.rigid)) toolSettings.rigid = s.rigid;
  if (s.router !== undefined && ROUTER_MODELS.includes(s.router)) toolSettings.router = s.router;
  if (s.dial !== undefined) toolSettings.dial = String(s.dial).slice(0, 120);
  if (s.material !== undefined && MATERIALS.some(m => m.id === s.material)) toolSettings.material = s.material;
  try { localStorage.setItem(KEY_SETTINGS, JSON.stringify(toolSettings)); } catch { /* egal */ }
  window.dispatchEvent(new CustomEvent(TOOLS_CHANGED));
}

/** Wählrad-Stufe für eine Drehzahl; null = keine Oberfräse eingestellt */
export function routerDial(rpm: number): DialPos | null {
  // nur Rust (inputs.rs); die Stufe am Rad stellt man danach von Hand ein
  return rustOnly("inputs_check", { job: { op: "dial", model: String(toolSettings.router ?? ""), own: String(toolSettings.dial ?? ""), rpm } }, "routerDial", (r: unknown) => r, () => true);
}

/** Eigene Wählrad-Tabelle („10000, 12000, 17000“) brauchbar? (2–12 Werte, aufsteigend, 500–60 000) – nur Rust; ohne Antwort nein */
export function dialTextOk(text: unknown): boolean {
  try {
    const r = rustNow<unknown>("inputs_check", { job: { op: "dial", model: "own", own: String(text ?? ""), rpm: 1 } });
    return r !== null && typeof r === "object";
  } catch { return false; }
}

export const TOOLS_CHANGED = "cnc-tools-changed";
const KEY_TOOLS = "cnc_craft_tool_library";
const KEY_ACTIVE = "cnc_craft_active_tool_id";
export const DEFAULT_PLUNGE = 300;
/** Eintauchwinkel für neue Werkzeuge (°) – schont kleine Fräser; bestehende Werkzeuge ohne Angabe tauchen senkrecht ein */
export const DEFAULT_RAMP = 3;

export let activeTool: MillingTool | null = null;
let tools: MillingTool[] = [];

// ---------------------------------------------------------------------
// Laden / Speichern
// ---------------------------------------------------------------------

export function initToolLibrary() {
  loadMaterials();
  try {
    const raw = localStorage.getItem(KEY_SETTINGS);
    if (raw) Object.assign(toolSettings, JSON.parse(raw));
  } catch { /* Standardwerte */ }
  try {
    const saved = localStorage.getItem(KEY_TOOLS);
    if (saved) {
      const raw = JSON.parse(saved);
      tools = sanitizeList(raw);
    }
  } catch { tools = []; }

  if (tools.length === 0) {
    tools = [
      sanitize({ id: "t1", name: t("lib.default1"), type: "endmill", diameter: 3.0, shankDia: 3.175, flutes: 1, stepZ: 1.5, feedrate: 1200, rpm: 18000, plungeFeed: 300, rampAngle: DEFAULT_RAMP }),
      sanitize({ id: "t2", name: t("lib.default2"), type: "endmill", diameter: 6.0, shankDia: 6, flutes: 2, fluteLen: 22, length: 50, stepZ: 2.0, feedrate: 1500, rpm: 12000, plungeFeed: 400, rampAngle: DEFAULT_RAMP })
    ];
    saveToStorage();
  }

  let savedActiveId: string | null = null;
  try { savedActiveId = localStorage.getItem(KEY_ACTIVE); } catch { /* egal */ }
  activeTool = tools.find(x => x.id === savedActiveId) || tools[0];
}

/** Gespeicherte oder eingelesene Liste prüfen – nur in Rust */
export function sanitizeList(list: any): MillingTool[] {
  if (!Array.isArray(list)) return [];
  return cleanListInRust<MillingTool>("cut_data_check", { op: "tools", raw: list }, "tools");
}

/** Ein Werkzeug prüfen – nur in Rust (wie sanitizeList) */
export function sanitize(x: any): MillingTool {
  const r = sanitizeList([x]);
  if (!r.length) throw new Error("tool: not usable");
  return r[0];
}

function saveToStorage() {
  try {
    localStorage.setItem(KEY_TOOLS, JSON.stringify(tools));
    if (activeTool) localStorage.setItem(KEY_ACTIVE, activeTool.id);
  } catch { /* Speicher voll/gesperrt – Werkzeuge gelten trotzdem bis zum Neustart */ }
}

function changed() {
  saveToStorage();
  window.dispatchEvent(new CustomEvent(TOOLS_CHANGED));
}

// ---------------------------------------------------------------------
// Öffentliche Funktionen (für CAM-Bereich, G-Code, Projekte)
// ---------------------------------------------------------------------

/**
 * Durchmesser, mit dem die Fräsbahnen gerechnet werden: Nenn-Ø minus Verschleiß-Ausgleich.
 * Kegel-Werkzeuge und Bohrer schneiden über ihre Form – dort zählt der Ausgleich nicht.
 */
export function cutDiameter(tool: Pick<MillingTool, "type" | "diameter" | "wearOffset">): number {
  if (CONE_TYPES.includes(tool.type) || tool.type === "taper") return tool.diameter;
  return Math.max(0.01, tool.diameter - (tool.wearOffset || 0));
}

export function getTools(): MillingTool[] {
  return tools;
}

export function getTool(id: string | undefined | null): MillingTool | null {
  if (!id) return null;
  return tools.find(x => x.id === id) || null;
}

/** Werkzeug für eine Form: eigenes Werkzeug, sonst das Standard-Werkzeug */
export function toolForShape(shape: any): MillingTool | null {
  return getTool(shape?.toolId) || activeTool || tools[0] || null;
}

export function setActiveTool(id: string) {
  const tool = getTool(id);
  if (!tool) return;
  activeTool = tool;
  changed();
}

export function addTool(data: Partial<MillingTool>): MillingTool {
  const tool = stamp(sanitize({ ...data, id: newToolId() }));
  tools.push(tool);
  changed();
  return tool;
}

export function updateTool(id: string, data: Partial<MillingTool>) {
  const i = tools.findIndex(x => x.id === id);
  if (i < 0) return;
  tools[i] = stamp(sanitize({ ...tools[i], ...data, id }));
  if (activeTool && activeTool.id === id) activeTool = tools[i];
  changed();
}

export function removeTool(id: string) {
  if (tools.length <= 1) return; // mindestens ein Werkzeug muss bleiben
  if (!getTool(id)) return;
  tools = tools.filter(x => x.id !== id);
  if (!activeTool || activeTool.id === id) activeTool = tools[0];
  noteRemoved("tools", [id]);
  changed();
}

/**
 * Projekt öffnen: Werkzeuge aus der Projektdatei, die hier noch fehlen, in die Bibliothek
 * übernehmen (gleiche ID mit anderen Werten -> neue ID, die Formen werden umgehängt).
 * Gibt die Anzahl neu übernommener Werkzeuge zurück.
 */
export function mergeProjectTools(list: any, shapes: any[]): number {
  const incoming = sanitizeList(list);
  let added = 0;
  for (const tool of incoming) {
    const same = tools.find(x => sameTool(x, tool));
    let newId = tool.id;
    if (same) newId = same.id;
    else {
      if (getTool(tool.id)) newId = newToolId();
      tools.push(stamp({ ...tool, id: newId }));
      added++;
    }
    if (newId !== tool.id) shapes.forEach(s => {
      if (s.toolId === tool.id) s.toolId = newId;
      if (s.cutData?.toolId === tool.id) s.cutData.toolId = newId; // Schnittwerte der Form (millProfiles.ts)
    });
  }
  if (added) changed();
  return added;
}

/** Werkzeuge, die von den Formen benutzt werden (für die Projektdatei) */
export function toolsUsedBy(shapes: any[]): MillingTool[] {
  const ids = new Set<string>();
  shapes.forEach(s => { const tl = toolForShape(s); if (tl) ids.add(tl.id); });
  return tools.filter(x => ids.has(x.id));
}

function sameTool(a: MillingTool, b: MillingTool) {
  return a.name === b.name && a.type === b.type && a.flutes === b.flutes && Math.abs(a.diameter - b.diameter) < 1e-6
    && Math.abs(a.stepZ - b.stepZ) < 1e-6 && a.feedrate === b.feedrate && a.rpm === b.rpm;
}

/** Werkzeug kopieren (gleiche Werte, neuer Name "… (Kopie)") */
export function duplicateTool(id: string): MillingTool | null {
  const src = getTool(id);
  if (!src) return null;
  const copy = stamp(sanitize({ ...src, id: newToolId(), name: t("lib.copyName", { name: src.name }) }));
  tools.splice(tools.indexOf(src) + 1, 0, copy);
  noteOrder("tools");
  changed();
  return copy;
}

/** Zwei Werkzeuge tauschen ihre Plätze (T-Nummern) – für ▲▼ in einer gefilterten Liste */
export function swapTools(a: string, b: string) {
  const i = tools.findIndex(x => x.id === a), j = tools.findIndex(x => x.id === b);
  if (i < 0 || j < 0 || i === j) return;
  [tools[i], tools[j]] = [tools[j], tools[i]];
  noteOrder("tools");
  changed();
}

function newToolId() {
  let id = "";
  do { id = "t" + Math.random().toString(36).substring(2, 9); } while (getTool(id));
  return id;
}

/** Nummer des Werkzeugs (Platz in der Bibliothek, ab 1) – wie die Marke "T2" auf der Zeichenfläche */
export function toolNumber(tool: MillingTool): number {
  const i = tools.findIndex(x => x.id === tool.id);
  return i < 0 ? 0 : i + 1;
}

/**
 * Farbe des Werkzeugs (nach Nummer). Bewusst andere Farben als die Fräs-Modi
 * (Blau/Gelb/Cyan/Rot) und die Auswahl (Grün), damit nichts verwechselt wird.
 */
const TOOL_COLORS = ["#ff9f43", "#c084fc", "#f472b6", "#a3e635", "#e2b882", "#94a3b8", "#818cf8", "#fda4af"];
export function toolColor(tool: MillingTool): string {
  const n = toolNumber(tool);
  return TOOL_COLORS[(Math.max(1, n) - 1) % TOOL_COLORS.length];
}

/** Kurzer Text für Auswahllisten: "T1 · Ø3 · 3 mm Schaftfräser" */
export function toolLabel(tool: MillingTool): string {
  return `T${toolNumber(tool)} · ${fmtDia(tool.diameter)} · ${tool.name}`;
}

/** Kurzinfo: "Schaftfräser · 2 Schneiden · Ø 3 mm · 1.5 mm/Durchgang · F1200 · S18000" */
export function toolInfo(tool: MillingTool): string {
  return `${toolTypeName(tool)} · ${t("tl.flutesN", { n: tool.flutes })}${CONE_TYPES.includes(tool.type) || tool.type === "taper" ? ` · ${fmt(tool.angle)}°` : ""}${tool.type === "taper" ? ` · R${fmt(tool.tipDia / 2)}` : ""}${tool.type === "threadmill" ? (tool.threadSingle ? ` · ${t("tl.single")}` : ` · P${fmt(tool.pitch || 1)}`) : ""} · `
    + t("tool.info", { d: fmt(tool.diameter), z: fmt(tool.stepZ), f: tool.feedrate, s: tool.rpm });
}

export function toolTypeName(tool: { type: ToolType }): string {
  return t("tl.type." + tool.type);
}

export function fmt(v: number): string {
  return String(Math.round(v * 100) / 100);
}

// ---------------------------------------------------------------------
// Sicherung (Export / Import, siehe libraryBackup.ts)
// ---------------------------------------------------------------------

/** Ganze Bibliothek für die Sicherungsdatei */
export function exportToolLibrary() {
  return { tools: tools.map(x => ({ ...x })), settings: { ...toolSettings }, active: activeTool?.id || null };
}

/**
 * Bibliothek aus einer Sicherung übernehmen.
 *   replace = true:  Liste, Einstellungen und Standard-Werkzeug werden ersetzt
 *   replace = false: fehlende Werkzeuge kommen dazu (gleiche werden übersprungen)
 * Gibt die Anzahl übernommener Werkzeuge zurück.
 */
export function importToolLibrary(data: any, replace: boolean): number {
  const list = sanitizeList(data?.tools);
  if (!list.length) return 0;
  if (!replace) return mergeProjectTools(list, []);
  // doppelte IDs in der Datei abfangen
  const seen = new Set<string>();
  const before = tools.map(x => x.id);
  tools = list.map(x => { const id = seen.has(x.id) ? newToolId() : x.id; seen.add(id); return stamp({ ...x, id }); });
  noteRemoved("tools", before.filter(id => !seen.has(id)));
  noteOrder("tools");
  activeTool = tools.find(x => x.id === data?.active) || tools[0];
  if (data?.settings && typeof data.settings === "object") {
    const s = data.settings;
    setToolSettings({ minRpm: s.minRpm, maxRpm: s.maxRpm, maxFeed: s.maxFeed, material: s.material });
  }
  changed();
  return tools.length;
}

/**
 * Werkstatt-Sync (libSync.ts): gemeinsamen Stand übernehmen. entries = lebende Einträge aus dem
 * Abgleich (werden hier mit sanitize geprüft), order = IDs in der gemeinsamen Reihenfolge.
 * false = nichts übernommen (leere Liste – mindestens ein Eintrag muss bleiben).
 */
export function applySyncedTools(entries: any[], order: string[]): boolean {
  const list = sortByOrder(sanitizeList(entries), order);
  if (!list.length) return false;
  // nichts anders (der Abgleich läuft jede Minute und bei jedem Fensterwechsel): nichts melden – sonst baute alles,
  // was auf Änderungen hört, neu auf (die Simulation hing dabei mitten im Plasma-Job, Andreas 30.11.)
  if (JSON.stringify(list) === JSON.stringify(tools)) return true;
  tools = list;
  activeTool = getTool(activeTool?.id) || tools[0];
  changed();
  return true;
}

// Bearbeiten-Dialog, Seite "Werkzeuge" und Schnittdaten-Rechner-Bedienung: ui/toolEditor.ts
