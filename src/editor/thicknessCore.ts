/**
 * MATERIALSTÄRKE ANPASSEN – die Rechnung (ohne Fenster, damit sie auch im Test und im Vergleich mit Rust läuft; das Fenster
 * ist thickness.ts). Zwilling in Rust: src-tauri/src/editops.rs (adjust_thickness, guess_thickness).
 */
import { MM_TO_PIXEL, type Pt, shapeToPaths, convertToPolyline, updatePolylineBounds, scaleShape, groupBounds, cloneShape, pathArea, pointInPath } from "../shapeTransform.ts";
import { offsetPolygon } from "../polyOffset.ts";

export interface ThickOptions {
  from: number;    // gezeichnete Stärke (mm)
  to: number;      // gemessene Stärke (mm)
  tol: number;     // ± mm, wie genau der Schlitz der alten Stärke entsprechen muss
  slots: boolean;
  tabs: boolean;
  holes: boolean;
  scale: number;   // ganzes Modell skalieren (%), 100 = nein
  kerf: number;    // Schnittspalt (mm)
}

export type MarkKind = "slot" | "tab" | "hole";
export interface ThickResult {
  shapes: any[];                          // geänderte Kopien (gleiche IDs wie die Originale)
  marks: { pts: Pt[]; kind: MarkKind }[]; // geänderte Stellen (für die Vorschau)
  slots: number; tabs: number; holes: number;
  tight: number;                          // erkannt, aber zu wenig Platz zum Verbreitern
}

const SIN_TOL = Math.sin(4 * Math.PI / 180);   // Wände dürfen ~4° schief sein
const MIN_WALL = 0.4 * MM_TO_PIXEL;           // kürzere Wände sind keine Schlitze (Zacken, Rundungen)

const sub = (a: Pt, b: Pt): Pt => ({ x: a.x - b.x, y: a.y - b.y });
const len = (v: Pt) => Math.hypot(v.x, v.y);
const dot = (a: Pt, b: Pt) => a.x * b.x + a.y * b.y;
const cross = (a: Pt, b: Pt) => a.x * b.y - a.y * b.x;
const unit = (v: Pt): Pt => { const l = len(v) || 1; return { x: v.x / l, y: v.y / l }; };

/** Doppelte und gerade durchlaufende Punkte weg (Importe zerlegen Kanten oft in mehrere Stücke) */
function simplify(src: Pt[]): Pt[] {
  let pts = src.map(p => ({ x: p.x, y: p.y }));
  const eps = 0.005 * MM_TO_PIXEL;
  for (let changed = true; changed && pts.length > 3;) {
    changed = false;
    for (let i = 0; i < pts.length && pts.length > 3; i++) {
      const a = pts[(i - 1 + pts.length) % pts.length], p = pts[i], b = pts[(i + 1) % pts.length];
      const ab = sub(b, a), l = len(ab);
      const off = l > 1e-9 ? Math.abs(cross(ab, sub(p, a))) / l : len(sub(p, a));
      if (len(sub(p, a)) < eps || off < eps && dot(sub(p, a), sub(b, p)) >= 0) { pts.splice(i, 1); i--; changed = true; }
    }
  }
  return pts;
}

/**
 * Schlitze / Zapfen in einer Kontur umrechnen. matSide = +1: Material links der Kanten (Umriss gegen den
 * Uhrzeigersinn oder Loch im Uhrzeigersinn), −1: rechts. w0 = alte Breite in Pixeln, w1 = neue.
 */
function adjustLoop(pts: Pt[], matSide: number, w0: number, w1: number, tol: number, o: ThickOptions, res: ThickResult): { idx: number[]; kind: MarkKind }[] {
  const n = pts.length;
  const found: { idx: number[]; kind: MarkKind }[] = [];
  if (n < 6) return found;
  const at = (i: number) => pts[((i % n) + n) % n];
  const used = new Set<number>();
  const moves: { idx: number[]; d: Pt }[] = [];
  for (let i = 0; i < n; i++) {
    const ids = [i, i + 1, i + 2, i + 3].map(k => k % n);
    if (ids.some(k => used.has(k))) continue;
    const [p1, p2, p3, p4] = ids.map(k => pts[k]);
    const m = sub(p3, p2), w = len(m);
    if (Math.abs(w - w0) > tol) continue;
    const d1 = sub(p2, p1), d2 = sub(p4, p3);
    if (len(d1) < MIN_WALL || len(d2) < MIN_WALL) continue;
    const mu = unit(m), u1 = unit(d1), u2 = unit(d2);
    if (Math.abs(dot(u1, mu)) > SIN_TOL || Math.abs(dot(u2, mu)) > SIN_TOL || dot(u1, u2) > -0.99) continue;
    // beide Ecken drehen gleich herum; zum Material hin = Zapfen (steht vor), vom Material weg = Schlitz
    const tab = cross(d1, m) * matSide > 0;
    if (tab ? !o.tabs : !o.slots) continue;
    const delta = (w1 - w) / 2;
    // beim Verbreitern muss vor und hinter dem Schlitz genug Kante übrig bleiben
    if (delta > 0) {
      const before = dot(sub(p1, at(i - 1)), mu), after = dot(sub(at(i + 4), p4), mu);
      if (before < delta + 0.05 * MM_TO_PIXEL || after < delta + 0.05 * MM_TO_PIXEL) { res.tight++; continue; }
    }
    ids.forEach(k => used.add(k));
    moves.push({ idx: [ids[0], ids[1]], d: { x: -mu.x * delta, y: -mu.y * delta } });
    moves.push({ idx: [ids[2], ids[3]], d: { x: mu.x * delta, y: mu.y * delta } });
    if (tab) res.tabs++; else res.slots++;
    found.push({ idx: ids, kind: tab ? "tab" : "slot" });
  }
  for (const mv of moves) for (const k of mv.idx) { pts[k].x += mv.d.x; pts[k].y += mv.d.y; }
  return found;
}

/** Rechteck-Loch (4 Ecken, rechte Winkel): Seite ≈ alte Stärke → in dieser Richtung auf die neue Stärke */
function adjustRectHole(pts: Pt[], w0: number, w1: number, tol: number, res: ThickResult): boolean {
  if (pts.length !== 4) return false;
  const e = [0, 1, 2, 3].map(i => sub(pts[(i + 1) % 4], pts[i]));
  for (let i = 0; i < 4; i++) if (Math.abs(dot(unit(e[i]), unit(e[(i + 1) % 4]))) > SIN_TOL) return false;
  let hit = false;
  // Breite in Richtung e[1] (Abstand der Seiten 0→1 und 2→3), dann in Richtung e[0]
  for (const [dir, a, b] of [[1, [0, 1], [2, 3]], [0, [3, 0], [1, 2]]] as [number, number[], number[]][]) {
    const w = len(e[dir]);
    if (Math.abs(w - w0) > tol) continue;
    const u = unit(e[dir]), delta = (w1 - w) / 2;
    for (const k of a) { pts[k].x -= u.x * delta; pts[k].y -= u.y * delta; }
    for (const k of b) { pts[k].x += u.x * delta; pts[k].y += u.y * delta; }
    hit = true;
  }
  if (hit) res.holes++;
  return hit;
}

/** Umrechnen auf Kopien der Formen – für Vorschau und Übernehmen */
export function adjustThickness(src: any[], o: ThickOptions): ThickResult {
  const res: ThickResult = { shapes: src.map(cloneShape), marks: [], slots: 0, tabs: 0, holes: 0, tight: 0 };
  const sc = o.scale > 0 ? o.scale / 100 : 1;
  if (Math.abs(sc - 1) > 1e-9) {
    const b = groupBounds(res.shapes);
    if (b) res.shapes.forEach(s => scaleShape(s, (b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2, sc, sc));
  }
  const w0 = o.from * sc * MM_TO_PIXEL, w1 = o.to * MM_TO_PIXEL, tol = Math.max(0.01, o.tol) * MM_TO_PIXEL;
  // nur Polylinien und Rechtecke haben Ecken; Kreise/Bögen bleiben
  const loops = res.shapes.map(s => (s.type === "polyline" && s.closed) || s.type === "rect" ? shapeToPaths(s)[0]?.pts || null : null);
  const areas = loops.map(p => (p && p.length >= 3 ? Math.abs(pathArea(p)) : 0));
  res.shapes.forEach((s, i) => {
    const raw = loops[i];
    if (!raw || raw.length < 3) return;
    // Loch = liegt in ungerade vielen größeren Konturen
    let depth = 0;
    loops.forEach((q, j) => { if (q && j !== i && areas[j] > areas[i] && pointInPath(raw[0].x, raw[0].y, q)) depth++; });
    const isHole = depth % 2 === 1;
    let pts = simplify(raw);
    const matSide = Math.sign(pathArea(pts)) * (isHole ? -1 : 1);
    const found = adjustLoop(pts, matSide, w0, w1, tol, o, res);
    for (const f of found) res.marks.push({ pts: f.idx.map(k => ({ x: pts[k].x, y: pts[k].y })), kind: f.kind });
    let changed = found.length > 0;
    if (!changed && isHole && o.holes && adjustRectHole(pts, w0, w1, tol, res)) {
      changed = true;
      res.marks.push({ pts: [...pts, pts[0]].map(p => ({ ...p })), kind: "hole" });
    }
    if (o.kerf > 0) {
      const off = offsetPolygon(pts, (isHole ? -1 : 1) * o.kerf / 2 * MM_TO_PIXEL, 0.01)[0];
      if (off && off.length >= 3) { pts = off; changed = true; }
    }
    if (!changed) return;
    if (s.type === "rect") convertToPolyline(s);
    s.points = pts;
    s.closed = true;
    delete s.bez; // Bézier-Knoten passen nicht mehr zu den verschobenen Ecken
    updatePolylineBounds(s);
  });
  return res;
}

/** Häufigste Breite schmaler U-Formen (1–12 mm) als Vorschlag für die gezeichnete Stärke */
export function guessThickness(src: any[]): number | null {
  const count = new Map<number, number>();
  for (const s of src) {
    if (!((s.type === "polyline" && s.closed) || s.type === "rect")) continue;
    const pts = simplify(shapeToPaths(s)[0]?.pts || []);
    const n = pts.length;
    if (n < 4) continue;
    for (let i = 0; i < n; i++) {
      const [p1, p2, p3, p4] = [0, 1, 2, 3].map(k => pts[(i + k) % n]);
      const m = sub(p3, p2), d1 = sub(p2, p1), d2 = sub(p4, p3);
      const w = len(m) / MM_TO_PIXEL;
      if (w < 1 || w > 12 || len(d1) < MIN_WALL || len(d2) < MIN_WALL) continue;
      const mu = unit(m);
      if (Math.abs(dot(unit(d1), mu)) > SIN_TOL || Math.abs(dot(unit(d2), mu)) > SIN_TOL || dot(unit(d1), unit(d2)) > -0.99) continue;
      const k = Math.round(w * 10) / 10;
      count.set(k, (count.get(k) || 0) + 1);
    }
  }
  let best: number | null = null, bestN = 0;
  count.forEach((c, k) => { if (c > bestN) { bestN = c; best = k; } });
  return best;
}
