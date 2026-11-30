/**
 * RE-IMPORT A DRAWING – matching (no UI, no DOM; tests in tests/reimport.test.ts, applying: reimportApply.ts)
 *
 * A drawing was changed in the CAD program and is read again. Which shape of the project belongs to which shape of
 * the new file? Only geometry comes from the file, everything set on a shape in CNC Craft stays.
 *
 * Frames: "file" = the drawing as the file has it, in drawing pixels (mm × 2, Y up). Every placed part has its own
 * transform M (file → bed): move, turn, mirror, uniform scale.
 *
 * 1. Where does each part lie? Shapes imported since this exists carry `imp` (origin record): three points of the
 *    shape in the file frame, so M comes out exactly, however the part was moved. Shapes of older projects have only
 *    `source` (file name): M is found by laying the new drawing over the part (`alignPool`). Shapes that share one M
 *    form a "cluster" (one placed drawing or part); copies, a second import and other beds are clusters of their own.
 * 2. Was the whole drawing moved in the file (new origin)? Then the parts stay where they lie on the bed.
 * 3. In each cluster: same curve at the same place = unchanged. The rest by handle/id – but only if handles have
 *    proven stable (many programs number them anew on every export) – and then by layer, size and place.
 * 4. Two equally good candidates are never guessed: "unclear", the shape stays as it is unless the user chooses.
 *
 * Layer names and handles are text from a foreign file: only compared here, never put into HTML.
 */
import { applyPt, controlPoints, isLinked, applyRigid, type Mat } from "./linkedCopies.ts";
import { scaleShape, shapeToPaths, type Pt } from "./shapeTransform.ts";

// =====================================================================
// ORIGIN RECORD ("imp")
// =====================================================================

/** How a contour was cut from a 3D model (to offer the same settings again) */
export interface MeshCut { v: string; h: number; p: number; holes: boolean; feat: boolean }

export interface ImpData {
  f: string;        // import run: two imports of the same file are told apart
  k?: string[];     // handles/ids of the file's elements this contour was made of
  l?: string;       // layer
  r: number[];      // reference points x,y … in the file frame (circle: centre)
  i: number[];      // their point numbers
  n: number;        // number of points (circle 0)
  len: number;      // length of the curve and
  area: number;     // enclosed area, in the file frame
  d?: number;       // milling depth that came from the file (3D model with detected pockets)
  m?: MeshCut;
}

export interface ImpMeta { f: string; k?: string[]; l?: string; d?: number; m?: MeshCut }

const r4 = (v: number) => { const n = Math.round(v * 1e4) / 1e4; return n === 0 ? 0 : n; };
const MAX_KEYS = 12;
const cutText = (s: unknown, n: number) => (typeof s === "string" ? s.slice(0, n) : "");

/** Keys/layer from a foreign file: short strings only */
export function cleanKeys(k: unknown): string[] | undefined {
  if (!Array.isArray(k)) return undefined;
  const out = [...new Set(k.map(x => cutText(x, 60)).filter(Boolean))].sort().slice(0, MAX_KEYS);
  return out.length ? out : undefined;
}

function cleanMesh(m: any): MeshCut | undefined {
  if (!m || typeof m !== "object" || !["top", "front", "left", "bottom", "back", "right"].includes(m.v)) return undefined;
  const h = Number(m.h), p = Number(m.p);
  if (!Number.isFinite(h) || !Number.isFinite(p) || p <= 0) return undefined;
  return { v: m.v, h, p, holes: m.holes !== false, feat: m.feat === true };
}

/** Origin record from a project file (untrusted): complete and sane, else null */
export function cleanImp(v: any): ImpData | null {
  if (!v || typeof v !== "object" || typeof v.f !== "string" || !v.f || v.f.length > 40) return null;
  if (!Array.isArray(v.r) || !Array.isArray(v.i) || v.r.length !== v.i.length * 2 || v.i.length < 1 || v.i.length > 3) return null;
  if (!v.r.every((x: any) => typeof x === "number" && Number.isFinite(x)) || !v.i.every((x: any) => Number.isInteger(x) && x >= 0)) return null;
  if (!Number.isInteger(v.n) || v.n < 0 || !Number.isFinite(v.len) || !Number.isFinite(v.area)) return null;
  const k = cleanKeys(v.k), l = cutText(v.l, 120), m = cleanMesh(v.m);
  return { f: v.f, r: v.r, i: v.i, n: v.n, len: v.len, area: v.area, ...(k ? { k } : {}), ...(l ? { l } : {}), ...(Number.isFinite(v.d) ? { d: v.d } : {}), ...(m ? { m } : {}) };
}

/** Write the origin record of a shape. `toFile` = transform bed → file (null: the shape already is in the file frame) */
export function stampImport(shape: any, toFile: Mat | null, meta: ImpMeta): void {
  const g = geoOf(shape, toFile);
  if (!g) { delete shape.imp; return; }
  const pts = g.circle ? [{ x: g.circle.x, y: g.circle.y }] : controlPoints(shape).map(p => (toFile ? applyPt(toFile, p) : p));
  if (!pts.length) { delete shape.imp; return; }
  // first point, the one farthest from it, and the one farthest from the line between them
  const idx = [0];
  let best = 1e-6, at = -1;
  pts.forEach((p, i) => { const d = Math.hypot(p.x - pts[0].x, p.y - pts[0].y); if (d > best) { best = d; at = i; } });
  if (at > 0) {
    idx.push(at);
    const a = pts[0], b = pts[at], len = best;
    let b2 = 1e-3, at2 = -1;
    pts.forEach((p, i) => { const d = Math.abs((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)) / len; if (d > b2) { b2 = d; at2 = i; } });
    if (at2 > 0) idx.push(at2);
  }
  const k = cleanKeys(meta.k), l = cutText(meta.l, 120);
  shape.imp = {
    f: meta.f, ...(k ? { k } : {}), ...(l ? { l } : {}),
    r: idx.flatMap(i => [r4(pts[i].x), r4(pts[i].y)]), i: idx, n: g.circle ? 0 : pts.length, len: r4(g.len), area: r4(g.area),
    ...(meta.d !== undefined ? { d: meta.d } : {}), ...(meta.m ? { m: meta.m } : {})
  } satisfies ImpData;
}

// =====================================================================
// GEOMETRY OF ONE SHAPE
// =====================================================================

export interface Geo {
  circle: { x: number; y: number; r: number } | null;
  pts: Pt[];
  closed: boolean;
  len: number; area: number;
  cx: number; cy: number;      // centre of the box
  size: number;                // diagonal of the box
  box: [number, number, number, number];
}

const scaleOf = (m: Mat) => Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2]));

/** Geometry of a shape, seen through `m` (null = as it is) */
export function geoOf(s: any, m: Mat | null): Geo | null {
  const path = shapeToPaths(s)[0];
  if (!path || path.pts.length < 2) return null;
  const pts = m ? path.pts.map(p => applyPt(m, p)) : path.pts;
  let len = 0, area = 0, x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  const n = pts.length;
  for (let i = 0; i < n; i++) {
    const p = pts[i], q = pts[(i + 1) % n];
    if (p.x < x0) x0 = p.x; if (p.x > x1) x1 = p.x;
    if (p.y < y0) y0 = p.y; if (p.y > y1) y1 = p.y;
    if (i < n - 1 || path.closed) len += Math.hypot(q.x - p.x, q.y - p.y);
    area += p.x * q.y - q.x * p.y;
  }
  if (!Number.isFinite(x0 + x1 + y0 + y1)) return null;
  const g: Geo = {
    circle: null, pts, closed: path.closed, len, area: path.closed ? Math.abs(area / 2) : 0,
    cx: (x0 + x1) / 2, cy: (y0 + y1) / 2, size: Math.hypot(x1 - x0, y1 - y0), box: [x0, y0, x1, y1]
  };
  if (s.type === "circle") {
    const c = m ? applyPt(m, { x: s.x, y: s.y }) : { x: s.x, y: s.y };
    const r = Math.abs(s.w) * (m ? scaleOf(m) : 1);
    g.circle = { ...c, r };
    g.cx = c.x; g.cy = c.y; g.len = 2 * Math.PI * r; g.area = Math.PI * r * r; g.size = 2 * r * Math.SQRT2;
    g.box = [c.x - r, c.y - r, c.x + r, c.y + r];
  }
  return g;
}

/** Same curve at the same place (0.02 mm) */
export const CURVE_TOL = 0.04;

/** Turn + move + mirror + uniform scale that carries `from` onto `to`, point by point (null = none) */
export function fitSimilar(from: Pt[], to: Pt[], tol: number): Mat | null {
  const n = from.length;
  if (!n || n !== to.length) return null;
  let fx = 0, fy = 0, tx = 0, ty = 0;
  for (let i = 0; i < n; i++) { fx += from[i].x; fy += from[i].y; tx += to[i].x; ty += to[i].y; }
  fx /= n; fy /= n; tx /= n; ty /= n;
  const go = (sg: number): Mat | null => {
    let sxx = 0, sxy = 0, suu = 0;
    for (let i = 0; i < n; i++) {
      const ux = sg * (from[i].x - fx), uy = from[i].y - fy, vx = to[i].x - tx, vy = to[i].y - ty;
      sxx += ux * vx + uy * vy; sxy += ux * vy - uy * vx; suu += ux * ux + uy * uy;
    }
    let k = suu > 1e-9 ? Math.hypot(sxx, sxy) / suu : 1;
    if (!(k > 1e-6)) return null;
    if (Math.abs(k - 1) < 1e-5) k = 1; // rounding of the reference points, not a scale
    let ang = suu > 1e-9 ? Math.atan2(sxy, sxx) : 0;
    const q = Math.round(ang / (Math.PI / 2)) * (Math.PI / 2);
    if (Math.abs(ang - q) < 1e-6) ang = q;
    const clean = (v: number) => (Math.abs(v) < 1e-12 ? 0 : Math.abs(v - 1) < 1e-12 ? 1 : Math.abs(v + 1) < 1e-12 ? -1 : v);
    const c = clean(Math.cos(ang)) * k, s = clean(Math.sin(ang)) * k;
    const m: Mat = [sg * c, sg * s, -s, c, 0, 0];
    m[4] = tx - (m[0] * fx + m[2] * fy); m[5] = ty - (m[1] * fx + m[3] * fy);
    for (let i = 0; i < n; i++) {
      const p = applyPt(m, from[i]);
      if (Math.hypot(p.x - to[i].x, p.y - to[i].y) > tol) return null;
    }
    return m;
  };
  return go(1) ?? go(-1);
}

export const scaleMat = (k: number): Mat => [k, 0, 0, k, 0, 0];

/** Place a shape of the file with M (in place, with the editor's own functions) */
export function applySimilar(s: any, m: Mat): any {
  const k = scaleOf(m);
  if (Math.abs(k - 1) > 1e-9) scaleShape(s, 0, 0, k, k);
  applyRigid(s, [m[0] / k, m[1] / k, m[2] / k, m[3] / k, m[4], m[5]]);
  return s;
}

/** One list of shapes of the project (a bed, or the hidden side of a bed). Pieces of a split part are not given */
export interface ReList { shapes: any[] }

/** Shapes of the new file in the file frame: like a normal import, `groupId` = part, `imp` = key/layer (stampImport) */
export interface PlanOptions {
  source: string;
  /** curve tolerance in pixels (3D models are cut into new triangles every time) */
  tol?: number;
  /** factor of the new file against the old one (unit in the file changed) and what to do about it */
  unit?: "before" | "file";
}

export type ItemKind = "same" | "changed" | "new" | "gone" | "edited" | "unclear";

export interface Item {
  id: number;
  kind: ItemKind;
  cluster: number;
  list: number;
  /** shape of the project (not for "new") */
  oldId?: string;
  /** index of the shape in the new file (not for "gone"/"unclear") */
  nu?: number;
  /** "unclear": indices of possible shapes of the file */
  cands?: number[];
  /** the candidate belongs to a shape that was edited in CNC Craft and changed in the file */
  conflict?: boolean;
  /** what differs: distance moved, size before/after, depth (all in mm) */
  moved?: number;
  size?: [number, number];
  /** width and height before and after, as drawn in the file (mm) */
  box?: [number, number, number, number];
  depth?: [number, number];
  /** only the depth changed, the contour is the same */
  depthOnly?: boolean;
  /** "new": a whole part that no placed part shows */
  part?: boolean;
}

export interface Cluster {
  list: number;
  /** file → bed */
  m: Mat;
  ids: string[];
  /** all shapes have an origin record */
  exact: boolean;
  /** several placements fit equally well: nothing is changed unless it matches exactly */
  ambiguous: boolean;
  /** the part lies elsewhere in the new file, it stays on the bed */
  movedInFile: boolean;
}

export interface Plan {
  clusters: Cluster[];
  items: Item[];
  /** indices of file shapes that are only candidates of unclear ones */
  openNew: { cluster: number; list: number; nu: number }[];
  /** nothing (or next to nothing) of the drawing was found in the file */
  different: boolean;
  /** the file is this many times larger than before (unit changed), 0 = no */
  unitFactor: number;
  /** placement factor (unit "file"): geometry of the file is placed this many times larger */
  grow: number;
  /** file shapes the plan refers to (scaled when the unit changed) */
  fresh: any[];
  keysUsed: boolean;
}

/** Shapes that take part: from this file, not a linked copy (it follows its original), not an image */
export function candidates(list: any[], source: string): any[] {
  return list.filter(s => s && s.source === source && !isLinked(s) && s.type !== "image" && !s.gen && shapeToPaths(s).length === 1);
}



export function countKinds(p: Plan, only?: (i: Item) => boolean): Record<ItemKind, number> {
  const n: Record<ItemKind, number> = { same: 0, changed: 0, new: 0, gone: 0, edited: 0, unclear: 0 };
  for (const i of p.items) if (!only || only(i)) n[i.kind]++;
  return n;
}
