/**
 * GEMEINSAME HELFER FÜR ALLE DATEI-IMPORTE
 *
 * Alle Importer liefern ihr Ergebnis in Millimetern mit Y nach OBEN
 * (wie an der Maschine). Kurven werden in kurze Geraden zerlegt,
 * Kreise bleiben als echte Kreise erhalten (werden dann mit G2 gefräst).
 */
import { rustNowBin } from "../wasm/rustNow.ts";

export interface Pt { x: number; y: number; }
/** Herkunft in der Datei (DXF-Handle bzw. SVG-id, Ebene) – nur für „Zeichnung neu einlesen“ (reimportMatch.ts), fremder Text */
export interface ImpOrigin { keys?: string[]; layer?: string; }
export interface ImpPath extends ImpOrigin { pts: Pt[]; closed: boolean; }
export interface ImpCircle extends ImpOrigin { cx: number; cy: number; r: number; }
export interface ImpText extends ImpOrigin { text: string; x: number; y: number; height: number; rotation: number; font?: string; }

export interface ImportResult {
  paths: ImpPath[];
  circles: ImpCircle[];
  texts: ImpText[];
  warnings: string[];
  info: string;
}

export function emptyResult(): ImportResult {
  return { paths: [], circles: [], texts: [], warnings: [], info: "" };
}

/** Maximale Abweichung beim Zerlegen von Kurven in Geraden (mm) */
export const CURVE_TOL = 0.01;

// =====================================================================
// 2D-MATRIX:  x' = a*x + c*y + e,  y' = b*x + d*y + f   (wie in SVG/PDF)
// =====================================================================

export type Mat = [number, number, number, number, number, number];


export function matMul(m: Mat, n: Mat): Mat {
  // Ergebnis: erst n, dann m anwenden
  return [
    m[0] * n[0] + m[2] * n[1],
    m[1] * n[0] + m[3] * n[1],
    m[0] * n[2] + m[2] * n[3],
    m[1] * n[2] + m[3] * n[3],
    m[0] * n[4] + m[2] * n[5] + m[4],
    m[1] * n[4] + m[3] * n[5] + m[5]
  ];
}

export function matApply(m: Mat, x: number, y: number): Pt {
  return { x: m[0] * x + m[2] * y + m[4], y: m[1] * x + m[3] * y + m[5] };
}

export function matTranslate(tx: number, ty: number): Mat { return [1, 0, 0, 1, tx, ty]; }
export function matScale(sx: number, sy: number): Mat { return [sx, 0, 0, sy, 0, 0]; }

/** Mittlerer Vergrößerungsfaktor einer Matrix (für Kurven-Genauigkeit) */
export function matScaleFactor(m: Mat): number {
  return Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) || 1;
}

/** Ist die Matrix ohne Verzerrung (Kreise bleiben Kreise)? */
export function matIsUniform(m: Mat): boolean {
  const sx = Math.hypot(m[0], m[1]), sy = Math.hypot(m[2], m[3]);
  const dot = m[0] * m[2] + m[1] * m[3];
  return Math.abs(sx - sy) < 1e-6 * Math.max(sx, sy) && Math.abs(dot) < 1e-6 * sx * sy;
}

// =====================================================================
// KURVEN ZERLEGEN
// =====================================================================



/** Anzahl Teilstücke für einen Bogen mit Radius r und Winkel sweep */
export function arcSegments(r: number, sweep: number, tol: number): number {
  if (r <= tol) return Math.max(2, Math.ceil(Math.abs(sweep) / (Math.PI / 4)));
  const step = 2 * Math.acos(Math.max(-1, 1 - tol / r));
  return Math.min(2000, Math.max(2, Math.ceil(Math.abs(sweep) / step)));
}

/**
 * Offene Linien zu Konturen verbinden – in Rust (src-wasm/importjoin.rs, Befehl import_join), sonst hier (joinPathsTs).
 * Kennungen/Ebenen sind fremder Text aus der Datei: sie gehen nur hin und zurück.
 */
export function joinPaths(paths: ImpPath[], tol: number): ImpPath[] {
  return joinPathsRust(paths, tol) ?? joinPathsTs(paths, tol);
}

function joinPathsRust(paths: ImpPath[], tol: number): ImpPath[] | null {
  if (!Number.isFinite(tol)) return null;
  let n = 0;
  const head: { n: number; closed: boolean; keys?: string[]; layer?: string }[] = [];
  for (const p of paths) {
    if (!Array.isArray(p.pts) || (p.keys !== undefined && !(Array.isArray(p.keys) && p.keys.every(k => typeof k === "string")))
      || (p.layer !== undefined && typeof p.layer !== "string")) return null;
    head.push({ n: p.pts.length, closed: !!p.closed, ...(p.keys ? { keys: p.keys } : {}), ...(p.layer !== undefined ? { layer: p.layer } : {}) });
    n += p.pts.length;
  }
  const h = new TextEncoder().encode(JSON.stringify({ tol, paths: head }));
  const buf = new Uint8Array(4 + h.length + n * 16), dv = new DataView(buf.buffer);
  dv.setUint32(0, h.length, true);
  buf.set(h, 4);
  let o = 4 + h.length;
  for (const p of paths) for (const q of p.pts) { dv.setFloat64(o, q.x, true); dv.setFloat64(o + 8, q.y, true); o += 16; }
  const r = rustNowBin("import_join", buf);
  const list = r?.head?.paths;
  if (!r || !Array.isArray(list)) return null;
  const f = new Float64Array(r.body.slice(0));
  if (list.reduce((s: number, p: { n: number }) => s + p.n, 0) * 2 !== f.length) return null;
  let k = 0;
  return list.map((p: { n: number; closed: boolean; keys?: string[]; layer?: string }) => {
    const pts: Pt[] = [];
    for (let i = 0; i < p.n; i++, k += 2) pts.push({ x: f[k], y: f[k + 1] });
    return { pts, closed: p.closed, ...(p.keys ? { keys: p.keys } : {}), ...(p.layer !== undefined ? { layer: p.layer } : {}) };
  });
}

/** dieselbe Rechnung in TypeScript (Ersatz ohne WebAssembly, Vergleich in tests/importJoinRust.test.ts) */
export function joinPathsTs(paths: ImpPath[], tol: number): ImpPath[] {
  const done: ImpPath[] = [];
  let open: Pt[][] = [];
  const from: ImpOrigin[] = []; // Herkunft zu open[i]

  for (const p of paths) {
    const pts = dedupe(p.pts, tol * 0.01);
    if (pts.length < 2) continue;
    if (p.closed) { done.push({ pts, closed: true, ...originOf([p]) }); continue; }
    // Offene Linie, deren Enden sich treffen -> geschlossen
    if (pts.length > 2 && dist(pts[0], pts[pts.length - 1]) <= tol) {
      pts.pop();
      done.push({ pts, closed: true, ...originOf([p]) });
      continue;
    }
    open.push(pts);
    from.push(p);
  }

  // Raster über die Endpunkte, damit es auch bei tausenden Linien schnell bleibt
  const cell = Math.max(tol * 4, 1e-6);
  const key = (p: Pt) => `${Math.floor(p.x / cell)},${Math.floor(p.y / cell)}`;
  const index = new Map<string, Set<number>>();
  const addIdx = (i: number) => {
    for (const p of [open[i][0], open[i][open[i].length - 1]]) {
      const k = key(p);
      if (!index.has(k)) index.set(k, new Set());
      index.get(k)!.add(i);
    }
  };
  const delIdx = (i: number) => {
    for (const p of [open[i][0], open[i][open[i].length - 1]]) index.get(key(p))?.delete(i);
  };
  open.forEach((_, i) => addIdx(i));
  const alive = open.map(() => true);

  const findNear = (p: Pt, self: number): { j: number; atStart: boolean } | null => {
    const cx = Math.floor(p.x / cell), cy = Math.floor(p.y / cell);
    let best: { j: number; atStart: boolean } | null = null;
    let bestD = tol;
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      const set = index.get(`${cx + dx},${cy + dy}`);
      if (!set) continue;
      for (const j of set) {
        if (j === self || !alive[j]) continue;
        const a = open[j][0], b = open[j][open[j].length - 1];
        const da = dist(p, a), db = dist(p, b);
        if (da <= bestD) { bestD = da; best = { j, atStart: true }; }
        if (db <= bestD) { bestD = db; best = { j, atStart: false }; }
      }
    }
    return best;
  };

  for (let i = 0; i < open.length; i++) {
    if (!alive[i]) continue;
    let chain = open[i];
    const parts = [from[i]];
    delIdx(i);
    alive[i] = false;
    let grew = true;
    while (grew) {
      grew = false;
      // am Ende anhängen
      const e = findNear(chain[chain.length - 1], -1);
      if (e) {
        let seg = open[e.j];
        delIdx(e.j); alive[e.j] = false;
        parts.push(from[e.j]);
        if (!e.atStart) seg = seg.slice().reverse();
        chain = chain.concat(seg.slice(1));
        grew = true;
        continue;
      }
      // vorne anhängen
      const s = findNear(chain[0], -1);
      if (s) {
        let seg = open[s.j];
        delIdx(s.j); alive[s.j] = false;
        parts.push(from[s.j]);
        if (s.atStart) seg = seg.slice().reverse();
        chain = seg.slice(0, -1).concat(chain);
        grew = true;
      }
    }
    if (chain.length > 2 && dist(chain[0], chain[chain.length - 1]) <= tol) {
      chain.pop();
      done.push({ pts: chain, closed: true, ...originOf(parts) });
    } else {
      done.push({ pts: chain, closed: false, ...originOf(parts) });
    }
  }
  return done;
}

/** Herkunft einer verbundenen Kontur: alle Kennungen; Ebene nur, wenn alle Stücke auf derselben liegen */
function originOf(parts: ImpOrigin[]): ImpOrigin {
  const keys = [...new Set(parts.flatMap(p => p.keys ?? []))].sort();
  const layer = parts[0]?.layer;
  return { ...(keys.length ? { keys } : {}), ...(layer && parts.every(p => p.layer === layer) ? { layer } : {}) };
}

function dist(a: Pt, b: Pt) { return Math.hypot(a.x - b.x, a.y - b.y); }

function dedupe(pts: Pt[], eps: number): Pt[] {
  const out: Pt[] = [];
  for (const p of pts) {
    if (!Number.isFinite(p.x) || !Number.isFinite(p.y)) continue;
    const l = out[out.length - 1];
    if (!l || dist(l, p) > eps) out.push({ x: p.x, y: p.y });
  }
  return out;
}

export function resultBounds(r: ImportResult) {
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  const add = (x: number, y: number) => {
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (y < minY) minY = y; if (y > maxY) maxY = y;
  };
  for (const p of r.paths) for (const q of p.pts) add(q.x, q.y);
  for (const c of r.circles) { add(c.cx - c.r, c.cy - c.r); add(c.cx + c.r, c.cy + c.r); }
  if (minX === Infinity) return null;
  return { minX, minY, maxX, maxY };
}

/** Text-Datei dekodieren: erst UTF-8, bei Fehlern Windows-1252 (ältere DXF-Dateien) */
export function decodeText(bytes: Uint8Array): string {
  try { return new TextDecoder("utf-8", { fatal: true }).decode(bytes); }
  catch { return new TextDecoder("windows-1252").decode(bytes); }
}
