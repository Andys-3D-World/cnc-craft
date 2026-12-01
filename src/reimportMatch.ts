/**
 * RE-IMPORT A DRAWING – matching (no UI, no DOM; tests in tests/reimport.test.ts, applying: reimportApply.ts).
 * The plan, the origin records and their check are worked out only in Rust (reimport.rs); here are the types and the calls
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
import { isLinked, applyRigid, type Mat } from "./linkedCopies.ts";
import { scaleShape, shapeToPaths } from "./shapeTransform.ts";
import { rustNow } from "./wasm/rustNow.ts";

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

const impOk = (v: any) => !!v && typeof v.f === "string" && Array.isArray(v.r) && Array.isArray(v.i) && Number.isFinite(v.n) && Number.isFinite(v.len) && Number.isFinite(v.area);

/** Origin record from a project file (untrusted): complete and sane, else null – checked only in Rust (reimport.rs) */
export function cleanImp(v: any): ImpData | null {
  if (v === null || v === undefined) return null;
  const r = rustNow<ImpData>("reimport_imp", { op: "clean", v: JSON.parse(JSON.stringify(v)) });
  return impOk(r) ? r : null;
}

/**
 * Write the origin record of a shape – worked out only in Rust (reimport.rs). `toFile` = transform bed → file (null: the
 * shape already is in the file frame). Without an answer the shape gets no record (re-import then finds it by its place).
 */
export function stampImport(shape: any, toFile: Mat | null, meta: ImpMeta): void {
  const lean = Object.fromEntries(Object.entries(shape).filter(([k, x]) => k !== "imp" && !(typeof x === "string" && x.length > 10000)));
  const r = rustNow<{ imp: ImpData | null }>("reimport_imp", { op: "stamp", shape: JSON.parse(JSON.stringify(lean)), toFile, meta: JSON.parse(JSON.stringify(meta)) });
  if (r && impOk(r.imp)) shape.imp = r.imp; else delete shape.imp;
}

// =====================================================================
// PLACING A SHAPE OF THE FILE
// =====================================================================

const scaleOf = (m: Mat) => Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2]));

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
