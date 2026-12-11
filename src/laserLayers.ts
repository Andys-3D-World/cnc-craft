/**
 * LASER-EBENEN (wie die "Cuts / Layers" in LightBurn)
 *
 * Jede Ebene hat eine Farbe und eigene Einstellungen: Linie oder Füllen, Leistung in %,
 * Geschwindigkeit, Durchgänge, Linienabstand/Winkel beim Füllen, Luftunterstützung.
 * Jede Form kann einer Ebene zugeordnet werden (shape.laserLayerId). Formen ohne Ebene
 * gehören zur Standard-Ebene (activeLayer).
 *
 * Für die Bibliothek (Reiter "Laser-Bibliothek", ui/laserLibPage.ts) zusätzlich Material, Dicke und Notiz.
 *
 * Außerdem die Laser-Maschineneinstellungen: höchster S-Wert ($30) und M4 (dynamische Leistung).
 * Änderungen lösen "cnc-laser-layers-changed" aus.
 */
import { t } from "./i18n/i18n";
import { loadRustUi } from "./rustUi";
import { rustOnly } from "./wasm/rustNow";
import { stamp, noteRemoved, noteOrder, sortByOrder } from "./syncStamp";
import type { ScanPoint } from "./scanOffset";
import { cleanListInRust, listRust, sameInRust } from "./layerCutsRust";

export type LaserMode = "line" | "fill" | "fill+line";
/** Füllen: Linien in eine Richtung, über Kreuz (zweites Mal um 90° gedreht) oder Ringe entlang der Kontur (ringFill.ts) */
export type FillKind = "lines" | "cross" | "rings";
export const FILL_KINDS: FillKind[] = ["lines", "cross", "rings"];

export interface LaserLayer {
  id: string;
  name: string;
  color: string;
  mode: LaserMode;
  power: number;      // Leistung in % (0–100) – bei „Füllen + Linie“ für die Linie
  speed: number;      // mm/min – bei „Füllen + Linie“ für die Linie
  fillPower: number;  // nur „Füllen + Linie“: Leistung % für die Fläche (meist weniger als für die Linie)
  fillSpeed: number;  // nur „Füllen + Linie“: Geschwindigkeit mm/min für die Fläche
  passes: number;     // Durchgänge
  interval: number;   // Linienabstand beim Füllen in mm
  angle: number;      // Winkel der Füll-Linien in Grad
  fillKind: FillKind; // wie die Fläche gefüllt wird
  air: boolean;       // Luftunterstützung (M8)
  leadIn: number;     // Freischnitt: Anfahrlänge in mm bei geschlossenen Konturen (0 = aus)
  overcut: number;    // Überlauf: nach dem Schließen so viele mm weiter auf der Kontur (0 = aus)
  zStep: number;      // Z je Durchgang: so viel mm tiefer je weiterem Linien-Durchgang (0 = aus, Grenzen in lasergcode.rs, z_depths)
  material: string;   // Material (frei, z. B. "Pappel-Sperrholz") – nur zur Übersicht
  thickness: number;  // Materialdicke in mm (0 = keine Angabe)
  notes: string;      // Notiz
  updated?: number;   // Werkstatt-Sync: letzte Änderung in ms (0 = vor dem Sync)
  device?: string;    // Werkstatt-Sync: Rechner der letzten Änderung
  cardStage?: number; // nur Testkarte (laserOverride): Reihenfolge, siehe testCard.ts
  scanMm?: number;    // nur Testkarte: fester Versatz hin/zurück statt des Werts aus den Einstellungen
  zOff?: number;      // nur Testkarte, Fokus-Leiter: so viel mm über der Starthöhe, siehe lasergcode.rs
}

export interface LaserSettings {
  sMax: number;       // S-Wert für 100 % (GRBL: $30, meist 1000)
  dynamic: boolean;   // M4 = Leistung passt sich der Geschwindigkeit an (empfohlen)
  avoidCut: boolean;  // Leerfahrten um schon ausgeschnittene Teile herum (siehe rapidAvoid.ts)
  optimizeOrder: boolean; // Linien-Reihenfolge mit kürzesten Leerfahrten (siehe cutOrder.ts)
  shareCuts: boolean; // was eine Kontur schon geschnitten hat, nicht noch einmal (pathops::shared_cuts)
  cornerPower: boolean;   // ohne M4: Leistung in Ecken nach der Bremsfahrt senken (siehe cornerPower.ts)
  cornerAccel: number;    // Beschleunigung der Maschine (mm/s²) für die Ecken-Leistung
  cornerMin: number;      // Ecken-Leistung: höchstens bis auf so viel % senken
  kerf: number;           // gemessene Schnittbreite in mm (Testkarte), 0 = nicht gemessen
  scanOffsets: ScanPoint[]; // gemessener Versatz hin/zurück je Geschwindigkeit, leer = kein Versatz (siehe scanOffset.ts)
}

export const LAYERS_CHANGED = "cnc-laser-layers-changed";
const KEY_LAYERS = "cnc_craft_laser_layers";
const KEY_ACTIVE = "cnc_craft_active_laser_layer";
const KEY_SETTINGS = "cnc_craft_laser_settings";

/** Farben wie in LightBurn – gut zu unterscheiden auf dunklem Grund */
export const LAYER_COLORS = [
  "#ff4040", "#3d8bff", "#2ecc71", "#ffb020", "#c06bff", "#00d0e0",
  "#ff6ec7", "#a0d911", "#ff8a3d", "#8a8fff", "#e0e0e0", "#b08960"
];

/** erste Farbe, die noch kein Eintrag hat */
export const freeColor = (list: { color: string }[]): string | undefined => LAYER_COLORS.find(c => !list.some(x => x.color === c));

export let activeLayer: LaserLayer | null = null;
let layers: LaserLayer[] = [];
export const laserSettings: LaserSettings = { sMax: 1000, dynamic: true, avoidCut: false, optimizeOrder: true, shareCuts: false, cornerPower: false, cornerAccel: 1000, cornerMin: 20, kerf: 0, scanOffsets: [] };

// ---------------------------------------------------------------------
// Laden / Speichern
// ---------------------------------------------------------------------

export function initLaserLayers() {
  try {
    const raw = localStorage.getItem(KEY_LAYERS);
    if (raw) {
      const list = JSON.parse(raw);
      layers = sanitizeList(list);
    }
  } catch { layers = []; }
  if (layers.length === 0) {
    // Vorgaben aus Rust (layercuts.rs), Reihenfolge = Laser-Reihenfolge
    layers = listRust("layer_cuts_check", { op: "laserDefaults", names: [t("laser.defEngrave"), t("laser.defMark"), t("laser.defCut")] }, "laserLayers");
    save();
  }
  let activeId: string | null = null;
  try { activeId = localStorage.getItem(KEY_ACTIVE); } catch { /* egal */ }
  activeLayer = layers.find(l => l.id === activeId) || layers.find(l => l.id === "L1") || layers[0];

  try {
    const raw = localStorage.getItem(KEY_SETTINGS);
    if (raw) {
      Object.assign(laserSettings, listRust("layer_cuts_check", { op: "laserSet", s: JSON.parse(raw), load: true }, "laserSettings"));
    }
  } catch { /* Standardwerte */ }
}

/** Gespeicherte oder eingelesene Liste prüfen – nur in Rust */
export function sanitizeList(list: any): LaserLayer[] {
  if (!Array.isArray(list)) return [];
  return cleanListInRust<LaserLayer>("layer_cuts_check", { op: "laser", raw: list }, "laserLayers");
}

/** Eine Ebene prüfen – nur in Rust (wie sanitizeList) */
function sanitize(x: any): LaserLayer {
  const r = sanitizeList([x]);
  if (!r.length) throw new Error("laser layer: not usable");
  return r[0];
}

function save() {
  try {
    localStorage.setItem(KEY_LAYERS, JSON.stringify(layers));
    if (activeLayer) localStorage.setItem(KEY_ACTIVE, activeLayer.id);
    localStorage.setItem(KEY_SETTINGS, JSON.stringify(laserSettings));
  } catch { /* egal */ }
}

function changed() {
  save();
  window.dispatchEvent(new CustomEvent(LAYERS_CHANGED));
  window.dispatchEvent(new Event("cnc-redraw"));
}

// ---------------------------------------------------------------------
// Öffentliche Funktionen
// ---------------------------------------------------------------------

export function getLayers(): LaserLayer[] {
  return layers;
}

export function getLayer(id: string | undefined | null): LaserLayer | null {
  if (!id) return null;
  return layers.find(l => l.id === id) || null;
}

/** Ebene einer Form: eigene Ebene, sonst Standard-Ebene */
export function layerForShape(shape: any): LaserLayer | null {
  return getLayer(shape?.laserLayerId) || activeLayer || layers[0] || null;
}

/**
 * Ebene mit eigenen Werten der Form (shape.laserOverride, z. B. Felder des Material-Testrasters).
 * Ohne eigene Werte = layerForShape. Die ID bekommt "~…" angehängt -> jede Wertekombination wird
 * im G-Code ein eigener Block (Ebenen-IDs selbst enthalten nie "~", siehe sanitize).
 */
export function effectiveLayer(shape: any): LaserLayer | null {
  const l = layerForShape(shape);
  const o = shape?.laserOverride;
  if (!l || !o || typeof o !== "object") return l;
  // eigene Werte der Form (Material-Testraster, Testkarte): nur Rust (layercuts.rs als WebAssembly)
  return rustOnly<LaserLayer>("layer_cuts_check", { job: { op: "effective", layer: l, override: o } }, "effectiveLayer", (x: unknown) => x,
    (x: any) => !!x && typeof x.id === "string" && typeof x.name === "string" && [x.power, x.speed, x.interval].every(Number.isFinite));
}

export function setActiveLayer(id: string) {
  const l = getLayer(id);
  if (!l) return;
  activeLayer = l;
  changed();
}

export function addLayer(data: Partial<LaserLayer>): LaserLayer {
  const color = data.color || freeColor(layers) || LAYER_COLORS[layers.length % LAYER_COLORS.length];
  const l = stamp(sanitize({ ...data, color, id: newLayerId() }));
  layers.push(l);
  changed();
  return l;
}

export function updateLayer(id: string, data: Partial<LaserLayer>) {
  const i = layers.findIndex(l => l.id === id);
  if (i < 0) return;
  layers[i] = stamp(sanitize({ ...layers[i], ...data, id }));
  if (activeLayer && activeLayer.id === id) activeLayer = layers[i];
  changed();
}

export function removeLayer(id: string) {
  if (layers.length <= 1 || !getLayer(id)) return;
  layers = layers.filter(l => l.id !== id);
  if (!activeLayer || activeLayer.id === id) activeLayer = layers[0];
  noteRemoved("laser", [id]);
  changed();
}

/**
 * Feste Ebene für einen Generator holen (Kennung, sonst gleicher Name) oder anlegen. Sie steht danach vor beforeId,
 * eigene Werte des Nutzers bleiben, nur die Art bleibt „Linie“. Beispiel: Faltlinien vor dem Ausschneiden.
 */
export function ensureLayerBefore(id: string, data: Partial<LaserLayer> & { name: string }, beforeId: string): LaserLayer {
  let l = getLayer(id) || layers.find(x => x.name === data.name) || null;
  if (!l) {
    l = stamp(sanitize({ ...data, mode: "line", color: data.color || freeColor(layers) || LAYER_COLORS[3], id }));
    layers.push(l);
  } else if (l.mode !== "line") {
    updateLayer(l.id, { mode: "line" });
    l = getLayer(l.id)!;
  }
  const from = layers.indexOf(l), to = layers.findIndex(x => x.id === beforeId);
  if (to >= 0 && from > to) {
    layers.splice(from, 1);
    layers.splice(to, 0, l);
    noteOrder("laser");
  }
  changed();
  return l;
}

/** Ebene in der Liste nach oben/unten schieben (Reihenfolge = Laser-Reihenfolge) */
export function moveLayer(id: string, dir: -1 | 1) {
  const i = layers.findIndex(l => l.id === id);
  const j = i + dir;
  if (i < 0 || j < 0 || j >= layers.length) return;
  [layers[i], layers[j]] = [layers[j], layers[i]];
  noteOrder("laser");
  changed();
}

/** Ebene kopieren (gleiche Werte, freie Farbe, Name "… (Kopie)"), steht direkt dahinter */
export function duplicateLayer(id: string): LaserLayer | null {
  const src = getLayer(id);
  if (!src) return null;
  const copy = stamp(sanitize({ ...src, id: newLayerId(), color: freeColor(layers) || src.color, name: t("lib.copyName", { name: src.name }) }));
  layers.splice(layers.indexOf(src) + 1, 0, copy);
  noteOrder("laser");
  changed();
  return copy;
}

/** Ganze Bibliothek für die Sicherungsdatei */
export function exportLaserLibrary() {
  return { layers: layers.map(l => ({ ...l })), settings: { ...laserSettings }, active: activeLayer?.id || null };
}

/** Aus einer Sicherung übernehmen (replace: alles ersetzen, sonst fehlende dazu). Anzahl übernommener Ebenen. */
export function importLaserLibrary(data: any, replace: boolean): number {
  const list = sanitizeList(data?.layers);
  if (!list.length) return 0;
  if (!replace) return mergeProjectLayers(list, []);
  const seen = new Set<string>();
  const before = layers.map(l => l.id);
  layers = list.map(l => { const id = seen.has(l.id) ? newLayerId() : l.id; seen.add(id); return stamp({ ...l, id }); });
  noteRemoved("laser", before.filter(id => !seen.has(id)));
  noteOrder("laser");
  activeLayer = layers.find(l => l.id === data?.active) || layers[0];
  if (data?.settings && typeof data.settings === "object") setLaserSettings({ sMax: data.settings.sMax, dynamic: data.settings.dynamic, avoidCut: data.settings.avoidCut, optimizeOrder: data.settings.optimizeOrder });
  changed();
  return layers.length;
}

export function setLaserSettings(s: Partial<LaserSettings>) {
  // Grenzen und erlaubte Werte: Rust (layercuts.rs) gibt nur die Felder zurück, die übernommen werden
  Object.assign(laserSettings, listRust("layer_cuts_check", { op: "laserSet", s }, "laserSettings"));
  save();
  window.dispatchEvent(new CustomEvent(LAYERS_CHANGED));
}

/** Projekt öffnen: fehlende Ebenen übernehmen (wie bei den Fräswerkzeugen) */
export function mergeProjectLayers(list: any, shapes: any[]): number {
  const incoming = sanitizeList(list);
  let added = 0;
  const at = sameInRust("laser", layers, incoming);
  incoming.forEach((l, i) => {
    const same = layers[at[i]];
    let newId = l.id;
    if (same) newId = same.id;
    else {
      if (getLayer(l.id)) newId = newLayerId();
      layers.push(stamp({ ...l, id: newId }));
      added++;
    }
    if (newId !== l.id) shapes.forEach(s => { if (s.laserLayerId === l.id) s.laserLayerId = newId; });
  });
  if (added) changed();
  return added;
}

/**
 * Werkstatt-Sync (libSync.ts): gemeinsamen Stand übernehmen. entries = lebende Einträge aus dem
 * Abgleich (werden hier mit sanitize geprüft), order = IDs in der gemeinsamen Reihenfolge.
 * false = nichts übernommen (leere Liste – mindestens ein Eintrag muss bleiben).
 */
export function applySyncedLayers(entries: any[], order: string[]): boolean {
  const list = sortByOrder(sanitizeList(entries), order);
  if (!list.length) return false;
  // nichts anders (der Abgleich läuft jede Minute und bei jedem Fensterwechsel): nichts melden – sonst baute alles,
  // was auf Änderungen hört, neu auf (die Simulation hing dabei mitten im Plasma-Job, Andreas 30.11.)
  if (JSON.stringify(list) === JSON.stringify(layers)) return true;
  layers = list;
  activeLayer = getLayer(activeLayer?.id) || layers[0];
  changed();
  return true;
}

export function layersUsedBy(shapes: any[]): LaserLayer[] {
  const ids = new Set<string>();
  shapes.forEach(s => { const l = layerForShape(s); if (l) ids.add(l.id); });
  return layers.filter(l => ids.has(l.id));
}

function newLayerId() {
  let id = "";
  do { id = "L" + Math.random().toString(36).substring(2, 8); } while (getLayer(id));
  return id;
}

export function layerHasFill(l: LaserLayer) {
  return l.mode === "fill" || l.mode === "fill+line";
}

/** Kurzinfo: "Füllen · 50 % · 3000 mm/min" */
export function layerInfo(l: LaserLayer): string {
  if (l.mode === "fill+line" && (l.fillPower !== l.power || l.fillSpeed !== l.speed))
    return t("laser.infoBoth", { mode: t("laser.mode." + l.mode), pf: l.fillPower, ff: l.fillSpeed, p: l.power, f: l.speed })
      + (l.passes > 1 ? ` · ${l.passes}×` : "");
  return t("laser.info", { mode: t("laser.mode." + l.mode), p: l.power, f: l.speed })
    + (l.passes > 1 ? ` · ${l.passes}×` : "");
}

// ---------------------------------------------------------------------
// Dialog: Ebene anlegen / bearbeiten
// ---------------------------------------------------------------------

export function openLayerDialog(layer: LaserLayer | null, onDone?: (l: LaserLayer | null) => void) {
  // das Fenster ist ein Rust-Teil (src-ui/layerw.rs); hier nur Vorlage, Speichern und Löschen
  const src: LaserLayer = layer || sanitize({
    id: "", name: "", color: freeColor(layers) || LAYER_COLORS[0],
    mode: "line", power: 50, speed: 1000, passes: 1, interval: 0.1, angle: 0
  });
  void loadRustUi().then(ui => ui!.layer_dlg_open({
    t, isNew: !layer, canDelete: !!layer && layers.length > 1, colors: LAYER_COLORS, kinds: FILL_KINDS, l: src,
    save: (data: Partial<LaserLayer>) => { if (layer) { updateLayer(layer.id, data); return getLayer(layer.id); } return addLayer(data); },
    remove: () => { if (layer) removeLayer(layer.id); },
    onDone: (r: LaserLayer | null) => onDone?.(r)
  }));
}
