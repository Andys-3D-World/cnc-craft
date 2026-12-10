/**
 * VERSCHACHTELN (Nesting, wie „Nest“ in LightBurn)
 *
 * Schiebt die Teile (Auswahl, sonst alles) möglichst eng aufs Bett – mit einstellbarem Abstand
 * zwischen den Teilen und zum Rand. Teile werden nach ihrer echten Form gesetzt (nicht nur als Kasten),
 * auf Wunsch gedreht (90° oder 45°) und auf Wunsch in Löcher großer Teile gelegt.
 *
 * So geht es: Jedes Teil wird auf ein Raster gezeichnet, dabei um den halben Abstand „dicker“ gemacht.
 * Zwei dicke Teile, die sich nicht überlappen, haben also mindestens den ganzen Abstand.
 * Rust bildet die Teile und rechnet alles drumherum (src-wasm/nestprep.rs), sucht die Plätze (src-tauri/src/nest.rs):
 * jedes Teil (größtes zuerst) an die unterste, dann linkeste freie Stelle. Das Fenster zeichnet nur die Raster (Canvas)
 * und legt die Teile danach hin (nestApply). Formen, die nicht verschachtelt werden, bleiben liegen und sind Hindernisse.
 */
import { app, bedSizeMm } from "./editorState";
import { getStock, hasUsedArea, stockClearance } from "../stock";
import { encode } from "../stockCore";
import { MM_TO_PIXEL, Bounds, Path, Pt, translateShape, rotateShape, shapeToPaths, shapeBounds } from "../shapeTransform";
import { rustNowIfKnown, rustOnly } from "../wasm/rustNow";
import { nestInRust, nestJob, type NestAnswer, type NestRecord } from "./nestRust";

export interface NestOptions {
  gapMm: number;       // Abstand zwischen den Teilen
  marginMm: number;    // Abstand zum Rand des Bettes
  rotate: "none" | "90" | "45" | "auto"; // auto = alle 15° + Winkel mit kleinstem Kasten
  holes: boolean;      // kleine Teile dürfen in Löcher großer Teile
  anchor: NestAnchor;  // wo das erste Teil hinkommt
  dir: NestDir;        // in welche Richtung es weitergeht
  container?: any;     // geschlossene Form (z. B. Reststück): nur darin verschachteln, Rand = marginMm
  ignoreBed?: boolean; // andere Formen auf dem Bett nicht als Hindernis sehen (Knotengraph: freie Kopien)
}

/** t/m/b = oben/Mitte/unten, l/c/r = links/Mitte/rechts */
export type NestAnchor = "tl" | "tc" | "tr" | "ml" | "mc" | "mr" | "bl" | "bc" | "br";
export type NestDir = "right" | "left" | "up" | "down";
export const NEST_ANCHORS: NestAnchor[] = ["tl", "tc", "tr", "ml", "mc", "mr", "bl", "bc", "br"];

/** failedIds: Formen der Teile, die nicht mehr aufs Bett gepasst haben (sie bleiben, wo sie waren) */
export interface NestResult { placed: number; failed: number; total: number; failedIds: string[] }

interface Mask { cols: number; rows: number; runs: [number, number][][]; ox: number; oy: number; cells: number }

// ---------------------------------------------------------------------
// Raster
// ---------------------------------------------------------------------

let rc: HTMLCanvasElement | null = null;

/** Zeichnet Formen (Welt-Pixel, schon gedreht) als Maske – um halfGap dicker */
function rasterize(paths: Path[], boxes: Bounds[], cell: number, halfGap: number, holes: boolean): Mask | null {
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  const grow = (x: number, y: number) => {
    if (x < minX) minX = x; if (x > maxX) maxX = x; if (y < minY) minY = y; if (y > maxY) maxY = y;
  };
  paths.forEach(p => p.pts.forEach(q => grow(q.x, q.y)));
  boxes.forEach(b => { grow(b.minX, b.minY); grow(b.maxX, b.maxY); });
  if (!isFinite(minX)) return null;

  const pad = halfGap + 2 * cell; // Luft, damit der dicke Rand nicht abgeschnitten wird
  const ox = minX - pad, oy = minY - pad;
  const cols = Math.max(1, Math.ceil((maxX - minX + 2 * pad) / cell));
  const rows = Math.max(1, Math.ceil((maxY - minY + 2 * pad) / cell));

  if (!rc) rc = document.createElement("canvas");
  rc.width = cols; rc.height = rows;
  const ctx = rc.getContext("2d", { willReadFrequently: true })!;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, cols, rows);
  // Welt → Raster: x nach rechts, y nach oben (im Bild ist Zeile 0 oben)
  const X = (x: number) => (x - ox) / cell;
  const Y = (y: number) => rows - (y - oy) / cell;
  ctx.fillStyle = "#000"; ctx.strokeStyle = "#000";
  ctx.lineJoin = "round"; ctx.lineCap = "round";
  ctx.lineWidth = Math.max(1, (2 * halfGap) / cell);

  const trace = (p: Path) => {
    p.pts.forEach((q, i) => i ? ctx.lineTo(X(q.x), Y(q.y)) : ctx.moveTo(X(q.x), Y(q.y)));
    if (p.closed) ctx.closePath();
  };
  const closed = paths.filter(p => p.closed && p.pts.length >= 3);
  if (holes) {
    // Löcher bleiben frei (gerade/ungerade-Regel)
    ctx.beginPath(); closed.forEach(trace); ctx.fill("evenodd");
  } else {
    closed.forEach(p => { ctx.beginPath(); trace(p); ctx.fill(); });
  }
  boxes.forEach(b => ctx.fillRect(X(b.minX), Y(b.maxY), (b.maxX - b.minX) / cell, (b.maxY - b.minY) / cell));
  ctx.beginPath(); paths.forEach(trace); ctx.stroke();
  boxes.forEach(b => ctx.strokeRect(X(b.minX), Y(b.maxY), (b.maxX - b.minX) / cell, (b.maxY - b.minY) / cell));

  const data = ctx.getImageData(0, 0, cols, rows).data;
  const runs: [number, number][][] = [];
  let cells = 0;
  for (let r = 0; r < rows; r++) {
    const ir = rows - 1 - r; // Bildzeile von oben → Rasterzeile von unten
    const row: [number, number][] = [];
    let start = -1;
    for (let c = 0; c <= cols; c++) {
      const on = c < cols && data[(ir * cols + c) * 4 + 3] > 0;
      if (on && start < 0) start = c;
      if (!on && start >= 0) { row.push([start, c - 1]); cells += c - start; start = -1; }
    }
    runs.push(row);
  }
  return { cols, rows, runs, ox, oy, cells };
}

/** Punktezüge der Formen; Formen ohne Punkte (z. B. Bilder) als Kasten */
function unitGeometry(members: any[]): { paths: Path[]; boxes: Bounds[] } {
  const paths: Path[] = [], boxes: Bounds[] = [];
  for (const s of members) {
    const ps = shapeToPaths(s), b = ps.length ? null : shapeBounds(s);
    paths.push(...ps);
    if (b) boxes.push(b);
  }
  return { paths, boxes };
}

function rotatePaths(paths: Path[], cx: number, cy: number, a: number): Path[] {
  if (!a) return paths;
  const c = Math.cos(a), s = Math.sin(a);
  return paths.map(p => ({
    closed: p.closed,
    pts: p.pts.map(q => ({ x: cx + (q.x - cx) * c - (q.y - cy) * s, y: cy + (q.x - cx) * s + (q.y - cy) * c }))
  }));
}

// ---------------------------------------------------------------------
// Hauptfunktion
// ---------------------------------------------------------------------

/**
 * only: diese Formen verschachteln (sonst Auswahl, sonst alles).
 * sets: mehrere Sätze (z. B. Original + Kopien, die noch übereinander liegen) – Teile werden je Satz gebildet,
 * sonst würde ein Loch aus Kopie 5 dem Teil aus Kopie 1 zugeordnet.
 */
export function nestShapes(opts: NestOptions, only?: any[], sets?: any[][], onRecord?: (r: NestRecord) => void): NestResult {
  const c = nestPrepare(opts, only, sets);
  if (!c) return { placed: 0, failed: 0, total: 0, failedIds: [] };
  const res = nestNow(c);
  onRecord?.({ ...c.rec, result: res });
  return nestApply(c, res);
}

/**
 * Wie nestShapes, aber in der App sucht Rust die Plätze über die Brücke (nest.rs, nest_check) – das Fenster wartet nicht.
 * Bei sehr großen Aufgaben oder wenn das scheitert, rechnet dieselbe Rust-Suche in der WebAssembly-Datei.
 */
export async function nestShapesAsync(opts: NestOptions, only?: any[], sets?: any[][]): Promise<NestResult> {
  const c = nestPrepare(opts, only, sets);
  if (!c) return { placed: 0, failed: 0, total: 0, failedIds: [] };
  const res = await nestInRust(c.rec);
  return nestApply(c, answerFits(c, res) ? res : nestNow(c));
}

/** Passt Rusts Antwort zu den Teilen? (jedes Teil genau einmal, Zahlen endlich) */
function answerFits(c: Prep, res: NestAnswer | null): res is NestAnswer {
  return !!res && Array.isArray(res.placed) && res.placed.length === c.units.length && res.placed.every(q => Number.isInteger(q.unit) && c.units[q.unit]
    && (!q.placed || [q.a, q.dx, q.dy].every(Number.isFinite))) && new Set(res.placed.map(q => q.unit)).size === c.units.length;
}

/** Platzsuche sofort in Rust (WebAssembly); ohne Antwort ein Fehler – das Fenster hat keine eigene Suche mehr */
function nestNow(c: Prep): NestAnswer {
  const res = rustNowIfKnown<NestAnswer>("nest_check", { job: nestJob(c.rec) });
  if (!answerFits(c, res)) throw new Error("nest_check: no answer from Rust");
  return res;
}

/** für den Test: Raster wie immer, die Plätze aus einer gegebenen Antwort (wie sie Rust schickt) */
export function nestWithAnswer(opts: NestOptions, only: any[] | undefined, sets: any[][] | undefined, ans: NestAnswer): NestResult {
  const c = nestPrepare(opts, only, sets);
  return c ? nestApply(c, ans) : { placed: 0, failed: 0, total: 0, failedIds: [] };
}

type Prep = NonNullable<ReturnType<typeof nestPrepare>>;

/** was Rust vorbereitet (nest_prepare): Auftrag ohne Raster, halber Abstand, gesperrte Zellen der Platte, die Teile */
interface Plan {
  rec: Omit<NestRecord, "sets" | "masks" | "obstacles" | "stock" | "outline" | "units">;
  half: number;
  stockCells: [number, number][] | null;
  outline: NestRecord["outline"];
  /** at: Formen [Satz, Nummer]; same: gleiche Form wie Teil Nr. …, dessen Masken um (sx, sy) verschoben; sonst angles */
  units: { at: [number, number][]; cx: number; cy: number; same?: number; sx: number; sy: number; angles: number[] }[];
}

/** Form ohne Bilddaten, als Kopie */
const lean = ({ img, ...rest }: any): any => JSON.parse(JSON.stringify(rest));

/** Teile bilden (Rust), Raster zeichnen (Hindernisse, Masken je Drehung) – noch nichts verschoben */
function nestPrepare(opts: NestOptions, only: any[] | undefined, sets: any[][] | undefined) {
  const st = app();
  const selIds = new Set<string>(st.selectedShapeIds);
  const list = only || (selIds.size ? st.shapes.filter((s: any) => selIds.has(s.id)) : st.shapes);
  const live: any[][] = sets ?? [list], setsIn = live.map(l => l.map(lean));
  const bed = bedSizeMm(), BW = bed.w * MM_TO_PIXEL, BH = bed.h * MM_TO_PIXEL;
  // Material-Platte: verbrauchte Fläche (Jobs, Kamera-Erkennung) und alles außerhalb der Platte meiden
  const { x, y, w, h, cell: plateCell, cols, rows, used } = getStock();
  const stock = hasUsedArea() || x || y || w < bed.w - 0.01 || h < bed.h - 0.01 ? { x, y, w, h, cell: plateCell, cols, rows, used: encode(used) } : null;
  const plan = rustOnly<Plan>("nest_prepare", {
    sets: setsIn, bed: [bed.w, bed.h], gapMm: opts.gapMm, marginMm: opts.marginMm, rotate: opts.rotate, anchor: opts.anchor, dir: opts.dir,
    container: opts.container ? lean(opts.container) : null, stock
  });
  if (!plan.units.length) return null;
  const units = plan.units.map(u => ({ members: u.at.map(([k, i]) => live[k][i]), cx: u.cx, cy: u.cy }));

  // Auftrag für die Platzsuche (nestRust.ts). Das Raster zeichnet nur das Fenster (Canvas)
  const rec: NestRecord = { sets: setsIn, ...plan.rec, masks: [], obstacles: [], stock: null, outline: plan.outline, units: [] };
  const { cell, tr, mx, my } = rec;
  // Welt → gedachtes Bett (gespiegelt bzw. über Eck gedreht)
  const tp = (q: Pt): Pt => {
    const x = mx ? BW - q.x : q.x, y = my ? BH - q.y : q.y;
    return tr ? { x: y, y: x } : { x, y };
  };
  const draw = (ps: Path[], bs: Bounds[]) => rasterize(ps.map(p => ({ closed: p.closed, pts: p.pts.map(tp) })), bs.map(b => {
    const a = tp({ x: b.minX, y: b.minY }), c = tp({ x: b.maxX, y: b.maxY });
    return { minX: Math.min(a.x, c.x), minY: Math.min(a.y, c.y), maxX: Math.max(a.x, c.x), maxY: Math.max(a.y, c.y) };
  }), cell, plan.half, opts.holes);
  // Nummer der Maske – gleiche Teile (Kopien) teilen sich eine Maske und in Rust die letzte Fundstelle
  const maskIds = new Map<object, number>();
  const maskId = (m: Mask) => {
    let id = maskIds.get(m.runs);
    if (id === undefined) { id = maskIds.size; maskIds.set(m.runs, id); rec.masks.push({ cols: m.cols, rows: m.rows, runs: m.runs, cells: m.cells }); }
    return id;
  };

  // Formen, die liegen bleiben, sind Hindernisse (die Umrandung selbst nicht – sie wird als „außen“ gesperrt)
  const moving = new Set(units.flatMap(u => u.members.map(s => s.id)));
  for (const s of (opts.ignoreBed ? [] : st.shapes) as any[]) {
    if (moving.has(s.id) || s === opts.container) continue;
    const g = unitGeometry([s]), m = draw(g.paths, g.boxes);
    // liegt nicht genau auf dem Raster → Rust trägt es auf beiden Nachbarzellen ein (lieber etwas zu viel Abstand)
    if (m) rec.obstacles.push({ mask: maskId(m), x: Math.floor(m.ox / cell), y: Math.floor(m.oy / cell) });
  }
  if (plan.stockCells) {
    // Abstand wie bei der Material-Platte einhalten (die Teile sind schon um den halben Abstand dicker; Rust macht dicker)
    const clear = stockClearance(units.flatMap(u => u.members)); // Werkzeug + Sicherheitsabstand
    rec.stock = { cells: plan.stockCells, grow: Math.ceil((clear * MM_TO_PIXEL - plan.half) / cell) };
  }

  const masks: { a: number; m: Mask }[][] = [];
  plan.units.forEach((u, k) => {
    const g = u.same === undefined ? unitGeometry(units[k].members) : null;
    masks.push(g
      ? u.angles.flatMap(a => { const m = draw(rotatePaths(g.paths, u.cx, u.cy, a), g.boxes); return m ? [{ a, m }] : []; })
      : masks[u.same!].map(({ a, m }) => ({ a, m: { ...m, ox: m.ox + u.sx, oy: m.oy + u.sy } })));
  });
  rec.units = masks.map(l => ({ size: l[0]?.m.cells || 0, masks: l.map(({ a, m }) => ({ a, mask: maskId(m), ox: m.ox, oy: m.oy })) }));
  return { units, rec };
}

/** Rusts Antwort übernehmen: je Teil drehen (um seine Mitte) und verschieben, dann ggf. der ganze Block mittig */
function nestApply(c: Prep, res: NestAnswer): NestResult {
  const failedIds: string[] = [];
  let failed = 0, placed = 0;
  const done: any[][] = [];
  for (const q of res.placed) {
    const u = c.units[q.unit];
    if (!q.placed) { failed++; failedIds.push(...u.members.map(s => s.id)); continue; }
    if (q.a) u.members.forEach(s => rotateShape(s, u.cx, u.cy, q.a!));
    u.members.forEach(s => translateShape(s, q.dx!, q.dy!));
    done.push(u.members);
    placed++;
  }
  const ce = res.centre;
  if (ce && ce.moved && Number.isFinite(ce.dx) && Number.isFinite(ce.dy)) done.forEach(m => m.forEach(s => translateShape(s, ce.dx!, ce.dy!)));
  return { placed, failed, total: c.units.length, failedIds };
}
