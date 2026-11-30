/**
 * VERSCHACHTELN (Nesting, wie „Nest“ in LightBurn)
 *
 * Schiebt die Teile (Auswahl, sonst alles) möglichst eng aufs Bett – mit einstellbarem Abstand
 * zwischen den Teilen und zum Rand. Teile werden nach ihrer echten Form gesetzt (nicht nur als Kasten),
 * auf Wunsch gedreht (90° oder 45°) und auf Wunsch in Löcher großer Teile gelegt.
 *
 * So geht es: Jedes Teil wird auf ein Raster gezeichnet, dabei um den halben Abstand „dicker“ gemacht.
 * Zwei dicke Teile, die sich nicht überlappen, haben also mindestens den ganzen Abstand.
 * Die Platzsuche rechnet Rust (src-tauri/src/nest.rs): jedes Teil (größtes zuerst) an die unterste, dann linkeste
 * freie Stelle. Das Fenster zeichnet nur die Raster (Canvas) und legt die Teile danach hin (nestApply).
 * Formen, die nicht verschachtelt werden, bleiben liegen und sind Hindernisse.
 */
import { app, bedSizeMm } from "./editorState";
import { getStock, hasUsedArea, stockFreeAt, stockClearance } from "../stock";
import {
  MM_TO_PIXEL, Bounds, Pt, groupBounds, translateShape, rotateShape, shapeToPaths, shapeBounds, pointInPath, pathArea
} from "../shapeTransform";
import { rustNowIfKnown } from "../wasm/rustNow";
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

/** Richtung, die von diesem Startpunkt aus in die Wand zeigen würde, ist nicht erlaubt */
export function nestDirAllowed(a: NestAnchor, d: NestDir): boolean {
  return !((a[1] === "l" && d === "left") || (a[1] === "r" && d === "right") || (a[0] === "t" && d === "up") || (a[0] === "b" && d === "down"));
}

/** failedIds: Formen der Teile, die nicht mehr aufs Bett gepasst haben (sie bleiben, wo sie waren) */
export interface NestResult { placed: number; failed: number; total: number; failedIds: string[] }

/** Diese Formen lassen sich ohne Verlust drehen (Bilder z. B. nicht) */
const ROTATABLE = new Set(["polyline", "circle", "arc", "line", "rect"]);

/** hint: Kennung der Maske – gleiche Teile (Kopien) teilen sich eine Maske und in Rust die letzte Fundstelle */
interface Mask {
  cols: number; rows: number; runs: [number, number][][]; ox: number; oy: number; cells: number;
  hint: { x: number; y: number; none: boolean };
}
interface Unit { members: any[]; canRotate: boolean }
type Paths = { pts: Pt[]; closed: boolean }[];

// ---------------------------------------------------------------------
// Teile bilden: Gruppen bleiben zusammen, Formen in Löchern gehören zum Teil drumherum
// ---------------------------------------------------------------------

function closedPaths(members: any[]): Pt[][] {
  const out: Pt[][] = [];
  for (const s of members) for (const p of shapeToPaths(s)) if (p.closed && p.pts.length >= 3) out.push(p.pts);
  return out;
}

function inside(a: Bounds, b: Bounds) {
  return a.minX >= b.minX && a.maxX <= b.maxX && a.minY >= b.minY && a.maxY <= b.maxY;
}

function buildUnits(list: any[]): Unit[] {
  const byKey = new Map<string, any[]>();
  for (const s of list) {
    const k = s.groupId || s.id;
    if (!byKey.has(k)) byKey.set(k, []);
    byKey.get(k)!.push(s);
  }
  const units: { members: any[]; b: Bounds; area: number }[] = [];
  byKey.forEach(members => {
    const b = groupBounds(members);
    if (b) units.push({ members, b, area: (b.maxX - b.minX) * (b.maxY - b.minY) });
  });

  // Kleines Teil liegt ganz in einer geschlossenen Kontur eines größeren → gehört dazu (Loch, Gravur …)
  units.sort((a, b) => a.area - b.area);
  const merged = new Set<number>();
  for (let i = 0; i < units.length; i++) {
    const u = units[i];
    const probe = shapeToPaths(u.members[0])[0]?.pts[0] || { x: u.b.minX, y: u.b.minY };
    for (let j = i + 1; j < units.length; j++) {
      const v = units[j];
      // gleich große Teile (z. B. Kopien übereinander) gehören nicht ineinander
      if (merged.has(j) || u.area >= v.area * 0.999 || !inside(u.b, v.b) || pathAreaMax(v.members) <= 0) continue;
      if (closedPaths(v.members).some(pts => pointInPath(probe.x, probe.y, pts))) {
        v.members.push(...u.members);
        merged.add(i);
        break;
      }
    }
  }
  return units.filter((_, i) => !merged.has(i)).map(u => ({
    members: u.members,
    canRotate: u.members.every(s => ROTATABLE.has(s.type))
  }));
}

function pathAreaMax(members: any[]): number {
  return closedPaths(members).reduce((m, pts) => Math.max(m, Math.abs(pathArea(pts))), 0);
}

// ---------------------------------------------------------------------
// Raster
// ---------------------------------------------------------------------

let rc: HTMLCanvasElement | null = null;

/** Zeichnet Formen (Welt-Pixel, schon gedreht) als Maske – um halfGap dicker */
function rasterize(paths: Paths, boxes: Bounds[], cell: number, halfGap: number, holes: boolean): Mask | null {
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

  const trace = (p: { pts: Pt[]; closed: boolean }) => {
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
  return { cols, rows, runs, ox, oy, cells, hint: { x: 0, y: 0, none: false } };
}

function unitGeometry(members: any[]): { paths: Paths; boxes: Bounds[] } {
  const paths: Paths = [];
  const boxes: Bounds[] = [];
  for (const s of members) {
    const ps = shapeToPaths(s);
    if (ps.length) paths.push(...ps.map(p => ({ pts: p.pts.map(q => ({ x: q.x, y: q.y })), closed: p.closed })));
    else { const b = shapeBounds(s); if (b) boxes.push(b); }
  }
  return { paths, boxes };
}

function rotatePaths(paths: Paths, cx: number, cy: number, a: number): Paths {
  if (!a) return paths;
  const c = Math.cos(a), s = Math.sin(a);
  return paths.map(p => ({
    closed: p.closed,
    pts: p.pts.map(q => ({ x: cx + (q.x - cx) * c - (q.y - cy) * s, y: cy + (q.x - cx) * s + (q.y - cy) * c }))
  }));
}

/** Drehwinkel, bei dem das Teil den kleinsten Kasten braucht (eine Kante der konvexen Hülle liegt dann waagerecht) */
function minBoxAngle(paths: Paths): number {
  const pts = paths.flatMap(p => p.pts).slice().sort((a, b) => a.x - b.x || a.y - b.y);
  if (pts.length < 3) return 0;
  const cross = (o: Pt, a: Pt, b: Pt) => (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
  const lower: Pt[] = [], upper: Pt[] = [];
  for (const p of pts) { while (lower.length >= 2 && cross(lower[lower.length - 2], lower[lower.length - 1], p) <= 0) lower.pop(); lower.push(p); }
  for (let i = pts.length - 1; i >= 0; i--) { const p = pts[i]; while (upper.length >= 2 && cross(upper[upper.length - 2], upper[upper.length - 1], p) <= 0) upper.pop(); upper.push(p); }
  const hull = lower.slice(0, -1).concat(upper.slice(0, -1));
  let bestA = 0, bestArea = Infinity;
  for (let i = 0; i < hull.length; i++) {
    const p = hull[i], q = hull[(i + 1) % hull.length];
    const a = -Math.atan2(q.y - p.y, q.x - p.x);
    const c = Math.cos(a), s = Math.sin(a);
    let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
    for (const h of hull) {
      const x = h.x * c - h.y * s, y = h.x * s + h.y * c;
      if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
    }
    const area = (x1 - x0) * (y1 - y0);
    if (area < bestArea - 1e-6) { bestArea = area; bestA = a; }
  }
  return bestA;
}

/** belegte Zellen als Läufe [Anfang, Länge] über das ganze Raster (für den Vergleich mit Rust) */
function runsOf(m: Uint8Array): [number, number][] {
  const out: [number, number][] = [];
  for (let i = 0; i < m.length; i++) {
    if (!m[i]) continue;
    const a = i;
    while (i + 1 < m.length && m[i + 1]) i++;
    out.push([a, i - a + 1]);
  }
  return out;
}

// ---------------------------------------------------------------------
// Hauptfunktion
// ---------------------------------------------------------------------

/** only: diese Formen verschachteln (sonst Auswahl, sonst alles) */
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
  return !!res && Array.isArray(res.placed) && res.placed.length === c.prepared.length && res.placed.every(q => Number.isInteger(q.unit) && c.prepared[q.unit]
    && (!q.placed || [q.a, q.dx, q.dy].every(Number.isFinite))) && new Set(res.placed.map(q => q.unit)).size === c.prepared.length;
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

/** Teile bilden, Raster zeichnen (Hindernisse, Platte, eigene Kontur, Masken je Drehung) – noch nichts verschoben */
function nestPrepare(opts: NestOptions, only: any[] | undefined, sets: any[][] | undefined) {
  const st = app();
  const selIds = new Set<string>(st.selectedShapeIds);
  const list = only || (selIds.size ? st.shapes.filter((s: any) => selIds.has(s.id)) : st.shapes);
  const units = sets ? sets.flatMap(buildUnits) : buildUnits(list);
  // für Rust: die Formen, aus denen die Teile entstehen (ohne Bilddaten) – Rust bildet die Teile zur Kontrolle noch einmal
  const setsIn = (sets ?? [list]).map(l => l.map((s: any) => { const { img, ...rest } = s; return JSON.parse(JSON.stringify(rest)); }));
  if (!units.length) return null;

  const bed = bedSizeMm();
  const BW = bed.w * MM_TO_PIXEL, BH = bed.h * MM_TO_PIXEL;

  // Gerechnet wird immer „ab unten links, nach rechts“ in einem gedachten Bett. Für andere Startpunkte und
  // Richtungen wird das Bett dafür gespiegelt (mx, my) bzw. über Eck gedreht (tr = erst nach oben/unten).
  // „Mitte“: von einer Seite aus legen, danach den fertigen Block mittig schieben.
  const anchor: NestAnchor = NEST_ANCHORS.includes(opts.anchor) ? opts.anchor : "bl";
  const dir: NestDir = nestDirAllowed(anchor, opts.dir) ? opts.dir : (anchor[1] === "r" ? "left" : "right");
  const tr = dir === "up" || dir === "down";
  const mx = anchor[1] === "r" || (anchor[1] === "c" && dir === "left");
  const my = anchor[0] === "t" || (anchor[0] === "m" && dir === "down");
  const centerX = anchor[1] === "c", centerY = anchor[0] === "m";
  const tp = (q: Pt): Pt => {
    const x = mx ? BW - q.x : q.x, y = my ? BH - q.y : q.y;
    return tr ? { x: y, y: x } : { x, y };
  };
  const tPaths = (ps: Paths): Paths => ps.map(p => ({ closed: p.closed, pts: p.pts.map(tp) }));
  const tBoxes = (bs: Bounds[]): Bounds[] => bs.map(b => {
    const a = tp({ x: b.minX, y: b.minY }), c = tp({ x: b.maxX, y: b.maxY });
    return { minX: Math.min(a.x, c.x), minY: Math.min(a.y, c.y), maxX: Math.max(a.x, c.x), maxY: Math.max(a.y, c.y) };
  });

  // Raster: höchstens ca. 600 Zellen je Seite, aber nicht feiner als 0,25 mm
  const cell = Math.max(0.25, Math.max(bed.w, bed.h) / 600) * MM_TO_PIXEL;
  // + 0,05 mm je Seite: Rundung im Raster, damit der Abstand nie kleiner als eingestellt wird
  const half = (Math.max(0, opts.gapMm) / 2 + 0.05) * MM_TO_PIXEL;
  const VW = tr ? BH : BW, VH = tr ? BW : BH;
  const grid = { cols: Math.floor(VW / cell), rows: Math.floor(VH / cell) };
  // Die Maske ist schon um den halben Abstand dicker → Rand entsprechend kleiner
  const lo = Math.max(0, Math.ceil((Math.max(0, opts.marginMm) * MM_TO_PIXEL - half) / cell));
  const hiX = grid.cols - lo, hiY = grid.rows - lo;
  // Auftrag für Rust (nestRust.ts): was die Platzsuche bekommt. Das Raster zeichnet nur das Fenster (Canvas)
  const rec: NestRecord = {
    sets: setsIn, cols: grid.cols, rows: grid.rows, lo, hiX, hiY, cell, tr, mx, my, cx: tr ? centerY : centerX, cy: tr ? centerX : centerY,
    masks: [], obstacles: [], stock: null, outline: null, units: []
  };
  const maskIds = new Map<object, number>();
  const maskId = (m: Mask) => {
    let id = maskIds.get(m.hint);
    if (id === undefined) { id = maskIds.size; maskIds.set(m.hint, id); rec.masks.push({ cols: m.cols, rows: m.rows, runs: m.runs, cells: m.cells }); }
    return id;
  };

  // Formen, die liegen bleiben, sind Hindernisse (die Umrandung selbst nicht – sie wird unten als „außen“ gesperrt)
  const moving = new Set(units.flatMap(u => u.members.map(s => s.id)));
  for (const s of (opts.ignoreBed ? [] : st.shapes) as any[]) {
    if (moving.has(s.id) || s === opts.container) continue;
    const g = unitGeometry([s]);
    const m = rasterize(tPaths(g.paths), tBoxes(g.boxes), cell, half, opts.holes);
    if (!m) continue;
    // liegt nicht genau auf dem Raster → Rust trägt es auf beiden Nachbarzellen ein (lieber etwas zu viel Abstand)
    const gx = Math.floor(m.ox / cell), gy = Math.floor(m.oy / cell);
    rec.obstacles.push({ mask: maskId(m), x: gx, y: gy });
  }

  // Material-Platte: verbrauchte Fläche (Jobs, Kamera-Erkennung) und alles außerhalb der Platte meiden
  const stock = getStock();
  const bedMm = bedSizeMm();
  if (hasUsedArea() || stock.x || stock.y || stock.w < bedMm.w - 0.01 || stock.h < bedMm.h - 0.01) {
    const used = new Uint8Array(grid.cols * grid.rows);
    for (let r = 0; r < grid.rows; r++) for (let c = 0; c < grid.cols; c++) {
      const vx = (c + 0.5) * cell, vy = (r + 0.5) * cell;
      const [px, py] = tr ? [vy, vx] : [vx, vy];
      const x = (mx ? BW - px : px) / MM_TO_PIXEL, y = (my ? BH - py : py) / MM_TO_PIXEL;
      if (!stockFreeAt(x, y, stock)) used[r * grid.cols + c] = 1;
    }
    // Abstand wie bei der Material-Platte einhalten (die Teile sind schon um den halben Abstand dicker; Rust macht dicker)
    const clear = stockClearance(units.flatMap(u => u.members)); // Werkzeug + Sicherheitsabstand
    const grow = Math.ceil((clear * MM_TO_PIXEL - half) / cell);
    rec.stock = { cells: runsOf(used), grow };
  }

  // Eigene Kontur: alles außerhalb sperren, mit dem Rand-Abstand nach innen (Löcher darin sind normale Hindernisse)
  const outline = opts.container ? shapeToPaths(opts.container).find(p => p.closed && p.pts.length >= 3)?.pts : null;
  if (outline) {
    const out = new Uint8Array(grid.cols * grid.rows);
    for (let r = 0; r < grid.rows; r++) for (let c = 0; c < grid.cols; c++) {
      const vx = (c + 0.5) * cell, vy = (r + 0.5) * cell;
      const [px, py] = tr ? [vy, vx] : [vx, vy];
      if (!pointInPath(mx ? BW - px : px, my ? BH - py : py, outline)) out[r * grid.cols + c] = 1;
    }
    const grow = Math.ceil((Math.max(0, opts.marginMm) * MM_TO_PIXEL - half) / cell);
    rec.outline = { cells: runsOf(out), grow };
  }

  const steps = opts.rotate === "auto" ? 24 : opts.rotate === "45" ? 8 : opts.rotate === "90" ? 4 : 1;
  // Gleiche Teile (z. B. Kopien vom Duplizieren) nur einmal rastern: Schlüssel = Form relativ zur Box-Ecke
  const cache = new Map<string, { b: Bounds; masks: { a: number; m: Mask }[] }>();
  const vShift = (dx: number, dy: number) => {
    const x = mx ? -dx : dx, y = my ? -dy : dy;
    return tr ? { x: y, y: x } : { x, y };
  };
  const prepared = units.map(u => {
    const g = unitGeometry(u.members);
    const b = groupBounds(u.members)!;
    const cx = (b.minX + b.maxX) / 2, cy = (b.minY + b.maxY) / 2;
    const r3 = (v: number) => Math.round(v * 1000);
    const key = u.members.map(s => s.type).join(",") + "|" + g.boxes.map(q => [q.minX - b.minX, q.minY - b.minY, q.maxX - b.minX, q.maxY - b.minY].map(r3).join(",")).join(";")
      + "|" + g.paths.map(p => (p.closed ? "c" : "o") + p.pts.map(q => r3(q.x - b.minX) + "," + r3(q.y - b.minY)).join(" ")).join(";");
    const hit = cache.get(key);
    if (hit) {
      const v = vShift(b.minX - hit.b.minX, b.minY - hit.b.minY);
      const masks = hit.masks.map(({ a, m }) => ({ a, m: { ...m, ox: m.ox + v.x, oy: m.oy + v.y } }));
      return { u, cx, cy, masks, size: masks[0]?.m.cells || 0 };
    }
    const masks: { a: number; m: Mask }[] = [];
    const angles: number[] = [];
    for (let i = 0; i < (u.canRotate ? steps : 1); i++) angles.push((i * 2 * Math.PI) / steps);
    if (u.canRotate && opts.rotate === "auto") {
      const best = minBoxAngle(g.paths);
      for (let k = 0; k < 4; k++) {
        const a = ((best + (k * Math.PI) / 2) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI);
        if (angles.every(b => Math.abs(b - a) > 0.01)) angles.push(a);
      }
    }
    // ein einzelner Kreis sieht gedreht genauso aus
    if (u.members.length === 1 && u.members[0].type === "circle") angles.length = 1;
    for (const a of angles) {
      const m = rasterize(tPaths(rotatePaths(g.paths, cx, cy, a)), tBoxes(g.boxes), cell, half, opts.holes);
      if (m) masks.push({ a, m });
    }
    cache.set(key, { b, masks });
    return { u, cx, cy, masks, size: masks[0]?.m.cells || 0 };
  });
  rec.units = prepared.map(p => ({ size: p.size, masks: p.masks.map(({ a, m }) => ({ a, mask: maskId(m), ox: m.ox, oy: m.oy })) }));
  return { units, prepared, rec };
}

/** Rusts Antwort übernehmen: je Teil drehen (um seine Mitte) und verschieben, dann ggf. der ganze Block mittig */
function nestApply(c: Prep, res: NestAnswer): NestResult {
  const failedIds: string[] = [];
  let failed = 0, placed = 0;
  const done: any[][] = [];
  for (const q of res.placed) {
    const p = c.prepared[q.unit];
    if (!q.placed) { failed++; failedIds.push(...p.u.members.map(s => s.id)); continue; }
    if (q.a) p.u.members.forEach(s => rotateShape(s, p.cx, p.cy, q.a!));
    p.u.members.forEach(s => translateShape(s, q.dx!, q.dy!));
    done.push(p.u.members);
    placed++;
  }
  const ce = res.centre;
  if (ce && ce.moved && Number.isFinite(ce.dx) && Number.isFinite(ce.dy)) done.forEach(m => m.forEach(s => translateShape(s, ce.dx!, ce.dy!)));
  return { placed, failed, total: c.units.length, failedIds };
}
