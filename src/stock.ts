/**
 * MATERIAL-PLATTE: verbrauchte Fläche merken (auch nach einem Neustart)
 *
 * Die Platte wird als feines Raster gespeichert (0,5–2 mm pro Zelle, je nach Größe).
 * Nach einem Job werden alle Zellen als "verbraucht" markiert,
 *   - über die das Werkzeug / der Laser / der Brenner geschnitten hat, und
 *   - die von Schnitten ganz umschlossen sind (das Teil ist ja herausgefallen).
 * Das funktioniert für jeden G-Code – egal ob aus der Zeichnung oder aus einer Datei.
 *
 * Für jede Maschinenart (Fräse / Laser / Plasma) und jedes Bett gibt es eine eigene Platte
 * (Bett 1 unter dem alten Schlüssel, Bett 2, 3 … unter "…_bed1", "…_bed2").
 * Koordinaten: wie im G-Code (mm, Nullpunkt links unten) – der Werkstück-Nullpunkt muss
 * also beim nächsten Mal wieder an derselben Stelle liegen.
 *
 * Außerdem:
 *   - prüfen, ob eine Form auf verbrauchter Fläche liegt (mit Sicherheitsabstand)
 *   - ausgewählte Formen automatisch auf eine freie Stelle schieben
 */
import { MM_TO_PIXEL } from "./shapeTransform";
import { encode, decode, footprintCells, footprintRust, type Footprint } from "./stockCore";
import { rustOnly } from "./wasm/rustNow";
import { getMachineMode, MachineMode } from "./machineMode";
import { toolForShape, getTools } from "./toolLibrary";
import { cutForShape, getCuts } from "./plasmaCuts";

export const STOCK_CHANGED = "cnc-stock-changed";

export interface StockJob { date: string; label: string; percent: number }

export interface Stock {
  w: number; h: number;        // Plattengröße in mm
  x: number; y: number;        // linke untere Ecke in der Zeichnung (mm, normal 0/0)
  thick: number;               // Materialdicke in mm (0 = nicht eingetragen)
  own: boolean;                // Maße vom Nutzer eingetragen (nur dann wird geprüft, ob alles ins Rohteil passt)
  cell: number;                // Rastergröße in mm
  cols: number; rows: number;
  used: Uint8Array;            // 1 = verbraucht (Zeile 0 = unten, y = 0)
  jobs: StockJob[];            // Verlauf (neueste zuletzt)
  undo: string | null;         // Stand vor der letzten Markierung (RLE)
  undos: string[];             // Stände davor (älteste zuerst, höchstens UNDO_STEPS) – „Zurücknehmen“ geht Schritt für Schritt
  version: number;             // ändert sich bei jeder Änderung (für Zwischenspeicher)
}

/** skipUsed: Formen auf verbrauchter Fläche nicht in den G-Code übernehmen */
export const stockOptions = { margin: 2, show: true, skipUsed: true };
const KEY_OPTIONS = "cnc_craft_stock_options";
const keyFor = (m: MachineMode, bed: number) => "cnc_craft_stock_" + m + (bed ? "_bed" + bed : "");
const MODES: MachineMode[] = ["mill", "laser", "plasma", "lathe"];
const stocks = new Map<string, Stock>();   // "mode:bed"
let bedIdx = 0;                            // aktives Bett (setzt beds.ts)

/** Aktives Bett wechseln → ab jetzt gilt dessen Platte */
export function setStockBed(i: number) {
  if (i === bedIdx) return;
  bedIdx = Math.max(0, i | 0);
  window.dispatchEvent(new CustomEvent(STOCK_CHANGED));
  window.dispatchEvent(new Event("cnc-redraw"));
}
export function stockBed(): number { return bedIdx; }

/** Bett i wurde gelöscht: die Platten der Betten dahinter rücken eine Stelle nach vorn */
export function removeStockBed(i: number, countBefore: number) {
  try {
    for (const m of MODES) {
      for (let b = i; b < countBefore - 1; b++) {
        const next = localStorage.getItem(keyFor(m, b + 1));
        if (next === null) localStorage.removeItem(keyFor(m, b)); else localStorage.setItem(keyFor(m, b), next);
      }
      localStorage.removeItem(keyFor(m, countBefore - 1));
    }
  } catch { /* egal */ }
  stocks.clear();
}
let versionCounter = 1;
const MAX_POS = 20000, MAX_THICK = 1000, UNDO_STEPS = 20;

// ---------------------------------------------------------------------
// Anlegen / Laden / Speichern
// ---------------------------------------------------------------------

function cellFor(w: number, h: number) {
  return Math.max(0.5, Math.ceil((Math.max(w, h) / 1200) * 10) / 10);
}

function blank(w: number, h: number): Stock {
  const cell = cellFor(w, h);
  const cols = Math.max(1, Math.ceil(w / cell)), rows = Math.max(1, Math.ceil(h / cell));
  return { w, h, x: 0, y: 0, thick: 0, own: false, cell, cols, rows, used: new Uint8Array(cols * rows), jobs: [], undo: null, undos: [], version: versionCounter++ };
}

export function initStock() {
  try {
    const raw = localStorage.getItem(KEY_OPTIONS);
    if (raw) {
      const o = JSON.parse(raw);
      if (Number.isFinite(+o.margin) && +o.margin >= 0) stockOptions.margin = +o.margin;
      if (typeof o.show === "boolean") stockOptions.show = o.show;
      if (typeof o.skipUsed === "boolean") stockOptions.skipUsed = o.skipUsed;
    }
  } catch { /* Standardwerte */ }
}

export function saveStockOptions() {
  try { localStorage.setItem(KEY_OPTIONS, JSON.stringify(stockOptions)); } catch { /* egal */ }
  window.dispatchEvent(new CustomEvent(STOCK_CHANGED));
  window.dispatchEvent(new Event("cnc-redraw"));
}

function bedMm(): { w: number; h: number } {
  const w = parseFloat((document.getElementById("bed-w") as HTMLInputElement | null)?.value || "300") || 300;
  const h = parseFloat((document.getElementById("bed-h") as HTMLInputElement | null)?.value || "300") || 300;
  return { w, h };
}

/** Platte der aktuellen Maschinenart */
export function getStock(mode: MachineMode = getMachineMode(), bed = bedIdx): Stock {
  let s = stocks.get(mode + ":" + bed);
  if (s) return s;
  try {
    const raw = localStorage.getItem(keyFor(mode, bed));
    if (raw) {
      const d = JSON.parse(raw);
      const b = blank(+d.w, +d.h);
      if (b.cell === +d.cell) {
        b.used = decode(String(d.used || ""), b.cols * b.rows);
        b.jobs = Array.isArray(d.jobs) ? d.jobs.slice(-50) : [];
        b.undo = typeof d.undo === "string" ? d.undo : null;
        b.undos = Array.isArray(d.undos) ? d.undos.filter((u: unknown) => typeof u === "string").slice(-UNDO_STEPS) : [];
        if (Math.abs(+d.x) <= MAX_POS) b.x = +d.x;
        if (Math.abs(+d.y) <= MAX_POS) b.y = +d.y;
        if (+d.thick > 0 && +d.thick <= MAX_THICK) b.thick = +d.thick;
        b.own = d.own === true;
        s = b;
      }
    }
  } catch { /* defekt -> neue Platte */ }
  if (!s) { const bed = bedMm(); s = blank(bed.w, bed.h); }
  stocks.set(mode + ":" + bed, s);
  return s;
}

function save(mode: MachineMode = getMachineMode(), bed = bedIdx) {
  const s = getStock(mode, bed);
  s.version = versionCounter++;
  try {
    localStorage.setItem(keyFor(mode, bed), JSON.stringify({
      w: s.w, h: s.h, x: s.x, y: s.y, thick: s.thick, own: s.own, cell: s.cell, used: encode(s.used), jobs: s.jobs, undo: s.undo, undos: s.undos
    }));
  } catch { /* zu groß / gesperrt – gilt trotzdem bis zum Neustart */ }
  window.dispatchEvent(new CustomEvent(STOCK_CHANGED));
  window.dispatchEvent(new Event("cnc-redraw"));
}

export function usedPercent(s: Stock = getStock()): number {
  let n = 0;
  for (let i = 0; i < s.used.length; i++) n += s.used[i];
  return s.used.length ? (n / s.used.length) * 100 : 0;
}

export function hasUsedArea(mode: MachineMode = getMachineMode(), bed = bedIdx): boolean {
  const s = getStock(mode, bed);
  for (let i = 0; i < s.used.length; i++) if (s.used[i]) return true;
  return false;
}

/** Neue Platte: alles frei (optional mit neuer Größe). Lage und Dicke bleiben. */
export function newPlate(w?: number, h?: number) {
  const mode = getMachineMode();
  const old = getStock(mode);
  const size = w && h ? { w, h } : { w: old.w, h: old.h };
  const s = blank(size.w, size.h);
  s.x = old.x; s.y = old.y; s.thick = old.thick; s.own = old.own;
  stocks.set(mode + ":" + bedIdx, s);
  save(mode);
}

/** Rohteil-Maße vom Nutzer: Lage und Dicke (die verbrauchte Fläche liegt auf der Platte und wandert mit) */
export function setStockPose(p: { x?: number; y?: number; thick?: number }) {
  const s = getStock();
  if (p.x !== undefined && Math.abs(p.x) <= MAX_POS) s.x = p.x;
  if (p.y !== undefined && Math.abs(p.y) <= MAX_POS) s.y = p.y;
  if (p.thick !== undefined && p.thick >= 0 && p.thick <= MAX_THICK) s.thick = p.thick;
  s.own = true;
  save();
}

/** Platte mit eigener Größe: alles frei, Lage und Dicke bleiben */
export function newOwnPlate(w: number, h: number) {
  getStock().own = true;
  newPlate(w, h);
}

/** Zurück zur Platte in der Größe des Arbeitsraums (wie ohne Eintrag) */
export function resetPlate() {
  const mode = getMachineMode(), b = bedMm();
  stocks.set(mode + ":" + bedIdx, blank(b.w, b.h));
  save(mode);
}

/** Stand der Platte zum Ablegen als Reststück (remnants.ts) */
export function plateSnapshot(): { w: number; h: number; thick: number; cell: number; used: string; percent: number } {
  const s = getStock();
  return { w: s.w, h: s.h, thick: s.thick, cell: s.cell, used: encode(s.used), percent: usedPercent(s) };
}

/**
 * Abgelegtes Reststück wieder als Platte der aktuellen Maschinenart und des aktiven Betts auflegen.
 * false = die Daten passen nicht (anderes Raster als diese Größe hier bekäme) – dann bleibt alles, wie es ist.
 */
export function loadPlateSnapshot(d: { w: number; h: number; thick?: number; cell: number; used: string }, label: string): boolean {
  const mode = getMachineMode();
  const old = getStock(mode);
  const s = blank(d.w, d.h);
  if (s.cell !== d.cell) return false;
  s.x = old.x; s.y = old.y; s.thick = d.thick || 0; s.own = old.own;
  s.used = decode(d.used, s.cols * s.rows);
  s.jobs = [{ date: new Date().toISOString(), label, percent: usedPercent(s) }];
  stocks.set(mode + ":" + bedIdx, s);
  save(mode);
  return true;
}

/**
 * Platte aus der Kamera-Erkennung (Beta): Platte = ganzes Bett, alles ohne Material ist „verbraucht“
 * (außerhalb der erkannten Platte und ihre Löcher). isUsed(x, y) in mm. Mit „Letzte Markierung zurück“
 * rückgängig, solange die Bettgröße gleich bleibt.
 */
export function applyPlateFromCamera(w: number, h: number, isUsed: (x: number, y: number) => boolean, label: string): number {
  const mode = getMachineMode();
  const old = getStock(mode);
  const s = blank(w, h);
  s.thick = old.thick; // die Kamera sieht keine Dicke; das Raster ist hier immer der ganze Arbeitsraum ab 0/0
  if (old.w === w && old.h === h && old.cell === s.cell && !old.x && !old.y) {
    s.undos = old.undo ? [...old.undos, old.undo].slice(-UNDO_STEPS) : old.undos.slice();
    s.undo = encode(old.used); s.jobs = old.jobs.slice();
  }
  for (let r = 0; r < s.rows; r++) for (let c = 0; c < s.cols; c++) {
    if (isUsed((c + 0.5) * s.cell, (r + 0.5) * s.cell)) s.used[r * s.cols + c] = 1;
  }
  const percent = usedPercent(s);
  s.jobs.push({ date: new Date().toISOString(), label, percent });
  s.jobs = s.jobs.slice(-50);
  stocks.set(mode + ":" + bedIdx, s);
  save(mode);
  return percent;
}

/** Ist diese Stelle (mm) frei – auf der Platte und nicht verbraucht? (für das Verschachteln) */
export function stockFreeAt(x: number, y: number, s: Stock = getStock()): boolean {
  x -= s.x; y -= s.y;
  if (x < 0 || y < 0 || x >= s.w || y >= s.h) return false;
  const c = Math.floor(x / s.cell), r = Math.floor(y / s.cell);
  return !s.used[r * s.cols + c];
}

/** Letzte Markierung zurücknehmen */
export function undoLastMark(): boolean {
  const s = getStock();
  if (!s.undo) return false;
  s.used = decode(s.undo, s.cols * s.rows);
  s.undo = s.undos.pop() ?? null;
  s.jobs.pop();
  save();
  return true;
}

// ---------------------------------------------------------------------
// Markieren aus G-Code
// ---------------------------------------------------------------------

/** Schnittbreite für die Markierung (größtes benutztes Werkzeug / Schnittspalt) */
export function cutWidthFor(shapes: any[], mode: MachineMode = getMachineMode()): number {
  if (mode === "laser") return 0.3;
  if (mode === "plasma") {
    let k = 0;
    for (const s of shapes) k = Math.max(k, cutForShape(s)?.kerf || 0);
    if (!k) k = Math.max(0, ...getCuts().map(c => c.kerf));
    return Math.max(0.5, k);
  }
  let d = 0;
  for (const s of shapes) d = Math.max(d, toolForShape(s)?.diameter || 0);
  if (!d) d = Math.max(0, ...getTools().map(t => t.diameter));
  return Math.max(0.5, d || 3);
}

/**
 * Markiert die verbrauchte Fläche eines Jobs.
 * upToLine: nur bis zu dieser Zeile (bei abgebrochenem Job); width: Schnittbreite in mm.
 * Rückgabe: neu verbrauchte Fläche in Prozent der Platte.
 */
export async function markFromGcode(lines: string[], label: string, width: number, upToLine = Infinity,
  mode: MachineMode = getMachineMode(), bed = bedIdx): Promise<number> {
  const s = getStock(mode, bed);
  const grid = { cols: s.cols, rows: s.rows, cell: s.cell, x: s.x, y: s.y }, undo = encode(s.used);
  // nur Rust markiert die Platte (stockgrid.rs, stock_mark_check); ohne Antwort bleibt sie, wie sie ist
  let r: { used: string };
  try {
    r = rustOnly<{ used: string }>("stock_mark_check", { job: { grid, before: undo, text: lines.join("\n"), width,
      upToLine: Number.isFinite(upToLine) ? upToLine : null, mode } }, "stockMark", (x: unknown) => x, (x: any) => typeof x?.used === "string");
  } catch (e) { console.warn("stock: Rust did not mark the plate –", e); return 0; }
  // die Platte wurde inzwischen neu angelegt oder anders markiert: nichts überschreiben
  if (s.cols !== grid.cols || s.rows !== grid.rows || encode(s.used) !== undo) return 0;
  const before = usedPercent(s);
  if (s.undo) { s.undos.push(s.undo); if (s.undos.length > UNDO_STEPS) s.undos.shift(); }
  s.undo = undo;
  s.used.set(decode(r.used, s.cols * s.rows));

  const after = usedPercent(s);
  s.jobs.push({ date: new Date().toISOString(), label, percent: Math.round(after * 10) / 10 });
  if (s.jobs.length > 50) s.jobs.shift();
  save(mode, bed);
  return after - before;
}

// ---------------------------------------------------------------------
// Fußabdruck von Formen (für Warnung und "freie Stelle")
// ---------------------------------------------------------------------

/** Radius des Werkzeugs/Strahls für eine Form in mm */
function shapeToolRadius(shape: any): number {
  const mode = getMachineMode();
  if (mode === "laser") return 0.15;
  if (mode === "plasma") return (cutForShape(shape)?.kerf || 1.5) / 2;
  return (toolForShape(shape)?.diameter || 3) / 2;
}

/** Abstand (mm), den Formen zur verbrauchten Fläche halten – wie bei „liegt auf verbrauchter Fläche“ (Verschachteln) */
export function stockClearance(shapes: any[]): number {
  let r = 0;
  for (const sh of shapes) r = Math.max(r, shapeToolRadius(sh));
  return 2 * r + stockOptions.margin;
}

const fpCache = new WeakMap<object, { sig: string; fp: Footprint }>();

function shapeSig(shape: any): string {
  let a = 0, b = 0;
  const pts = shape.points || [];
  for (let i = 0; i < pts.length; i++) { a += pts[i].x * (i % 7 + 1); b += pts[i].y * (i % 5 + 1); }
  return [shape.type, shape.x, shape.y, shape.w, shape.h, shape.midX, shape.midY, pts.length, a.toFixed(2), b.toFixed(2)].join("|");
}

/** Fußabdruck einer Form mit Rand (2 × Werkzeugradius + Sicherheitsabstand), zwischengespeichert (stockCore.ts) */
function footprint(shape: any, s: Stock): Footprint {
  const R = 2 * shapeToolRadius(shape) + stockOptions.margin;
  const sig = shapeSig(shape) + "|" + s.cell + "|" + s.x + "|" + s.y + "|" + R + "|" + getMachineMode();
  const c = fpCache.get(shape);
  if (c && c.sig === sig) return c.fp;
  // Rust rechnet die Zellen (stockgrid.rs); ohne WebAssembly wie bisher hier
  const fp = footprintRust(shape, s, R) ?? footprintCells(shape, s, R);
  fpCache.set(shape, { sig, fp });
  return fp;
}

/** Liegt die Form (mit Sicherheitsabstand) auf verbrauchter Fläche? */
const overlapCache = new WeakMap<object, { key: string; v: boolean }>();
export function shapeOnUsedArea(shape: any): boolean {
  const s = getStock();
  const key = shapeSig(shape) + "|" + s.version + "|" + stockOptions.margin + "|" + getMachineMode();
  const c = overlapCache.get(shape);
  if (c && c.key === key) return c.v;
  const fp = footprint(shape, s);
  let v = false;
  for (let i = 0; i < fp.cells.length && !v; i += 2) {
    const cc = fp.cells[i], rr = fp.cells[i + 1];
    if (cc >= 0 && rr >= 0 && cc < s.cols && rr < s.rows && s.used[rr * s.cols + cc]) v = true;
  }
  overlapCache.set(shape, { key, v });
  return v;
}

/** Warnungen für den G-Code (Formen auf verbrauchter Fläche) */
export function stockWarnings(shapes: any[], msg: (n: number) => string): string[] {
  if (!hasUsedArea()) return [];
  const bad = shapes.filter(sh => shapeOnUsedArea(sh)).length;
  return bad ? [msg(bad)] : [];
}

/** Eingetragenes Rohteil (Maße vom Nutzer), sonst null – dann gibt es nichts zu prüfen */
export function ownStock(): Stock | null {
  const s = getStock();
  return s.own ? s : null;
}

/**
 * Ausgewählte Formen auf die nächste freie Stelle schieben (von links unten aus gesucht).
 * Hindernisse: verbrauchte Fläche + alle anderen Formen (mit Abstand).
 * Rückgabe: Verschiebung in Welt-Pixeln, oder null wenn kein Platz ist.
 */
export async function findFreeSpot(selected: any[], others: any[]): Promise<{ dx: number; dy: number } | null> {
  const s = getStock();
  // nur Rust sucht die Stelle (stockgrid.rs, free_spot_check). Bilder nur mit Maßen
  const plain = (sh: any) => (sh.type === "image" ? { id: sh.id, type: sh.type, x: sh.x, y: sh.y, w: sh.w, h: sh.h } : JSON.parse(JSON.stringify(sh)));
  const withR = (sh: any) => ({ shape: plain(sh), R: 2 * shapeToolRadius(sh) + stockOptions.margin });
  const job = { grid: { cols: s.cols, rows: s.rows, cell: s.cell, x: s.x, y: s.y }, used: encode(s.used), selected: selected.map(withR), others: others.map(withR) };
  // die Antwort kommt als { r } (null = kein Platz)
  return rustOnly<{ dx: number; dy: number } | null>("free_spot_check", { job }, "freeSpot", (x: unknown) => x,
    (x: any) => x === null || (Number.isFinite(x?.dx) && Number.isFinite(x?.dy)));
}

// ---------------------------------------------------------------------
// Zeichnen
// ---------------------------------------------------------------------

let imgCache: { version: number; canvas: HTMLCanvasElement } | null = null;

function usedImage(s: Stock): HTMLCanvasElement {
  if (imgCache && imgCache.version === s.version) return imgCache.canvas;
  const cv = document.createElement("canvas");
  cv.width = s.cols; cv.height = s.rows;
  const ctx = cv.getContext("2d")!;
  const img = ctx.createImageData(s.cols, s.rows);
  for (let r = 0; r < s.rows; r++) {
    const yImg = s.rows - 1 - r; // Bild-Zeile 0 = oben
    for (let c = 0; c < s.cols; c++) {
      if (!s.used[r * s.cols + c]) continue;
      const o = (yImg * s.cols + c) * 4;
      const stripe = (c + r) % 8 < 3;
      img.data[o] = 255; img.data[o + 1] = 90; img.data[o + 2] = 60;
      img.data[o + 3] = stripe ? 120 : 50;
    }
  }
  ctx.putImageData(img, 0, 0);
  imgCache = { version: s.version, canvas: cv };
  return cv;
}

/** Verbrauchte Fläche + Plattenumriss auf die Zeichenfläche malen (vor den Formen) */
export function drawStock(ctx: CanvasRenderingContext2D, sx: (x: number) => number, sy: (y: number) => number, scale: number) {
  const s = getStock();
  const bed = bedMm();
  const x0 = sx(s.x * MM_TO_PIXEL), y1 = sy((s.y + s.h) * MM_TO_PIXEL);
  const w = s.w * MM_TO_PIXEL * scale, h = s.h * MM_TO_PIXEL * scale;
  if (stockOptions.show && hasUsedArea()) {
    ctx.save();
    ctx.imageSmoothingEnabled = false;
    // Das Raster ist evtl. etwas größer als die Platte (ganze Zellen) -> oben an der Rasterkante ausrichten
    const yTop = sy((s.y + s.rows * s.cell) * MM_TO_PIXEL);
    ctx.drawImage(usedImage(s), 0, 0, s.cols, s.rows, x0, yTop, s.cols * s.cell * MM_TO_PIXEL * scale, s.rows * s.cell * MM_TO_PIXEL * scale);
    ctx.restore();
  }
  // Plattenumriss, wenn die Platte kleiner/größer als der Arbeitsraum ist
  if (s.x || s.y || Math.abs(s.w - bed.w) > 0.01 || Math.abs(s.h - bed.h) > 0.01) {
    ctx.save();
    // eingetragenes Rohteil: Fläche leicht tönen, damit man sieht, wo Material liegt
    if (s.own) { ctx.fillStyle = "rgba(255,176,32,0.07)"; ctx.fillRect(x0, y1, w, h); }
    ctx.strokeStyle = "#ffb020";
    ctx.setLineDash([8, 5]);
    ctx.lineWidth = 1.5;
    ctx.strokeRect(x0, y1, w, h);
    ctx.restore();
  }
}

/** Kleine Vorschau der Platte (für die Abfrage beim Start) */
export function drawStockPreview(canvas: HTMLCanvasElement, mode: MachineMode) {
  const s = getStock(mode);
  const ctx = canvas.getContext("2d")!;
  const k = Math.min(canvas.width / s.w, canvas.height / s.h);
  const w = s.w * k, h = s.h * k, ox = (canvas.width - w) / 2, oy = (canvas.height - h) / 2;
  ctx.fillStyle = "#16161c";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.fillStyle = "#24242c";
  ctx.fillRect(ox, oy, w, h);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(usedImage(s), 0, 0, s.cols, s.rows, ox, oy + h - s.rows * s.cell * k, s.cols * s.cell * k, s.rows * s.cell * k);
  ctx.strokeStyle = "#ffb020";
  ctx.strokeRect(ox + 0.5, oy + 0.5, w - 1, h - 1);
}
