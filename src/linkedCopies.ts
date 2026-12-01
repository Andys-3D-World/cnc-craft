/**
 * LINKED COPIES (series production: 20 identical parts on a sheet – change one hole in the original, all 20 follow)
 *
 * Data (all in the project file, older versions simply see normal shapes):
 *   copy:     `link = { of, m, h }`  of = id of the original shape (on any bed or side),
 *             m = rigid transform (move, turn, mirror) from the original's own frame to the copy,
 *             h = stamp of the original at the time the copy was last built (refresh only rebuilds when it changed).
 *   original: `linkFrame` (only when it was moved/turned/mirrored after copies were made) – its own frame,
 *             so moving the original does NOT move the copies.
 * Every copy is a complete, normal shape (points in world coordinates). CAM, nesting, simulation, split and the
 * G-code check therefore work on copies without knowing about links. Copies are rebuilt from the original:
 *   copy geometry = m ∘ frame⁻¹ ∘ original.
 *
 * Rules:
 *   - Move / turn / mirror a copy: free (the copy keeps its own place). Detected by fitting a rigid transform.
 *   - Any other change on a copy (nodes, size, settings): not allowed – the copy is rebuilt from the original and
 *     `blocked` is counted, so the editor can say "edit the original or unlink".
 *   - Change the original: every copy follows (geometry and all settings).
 *   - Original deleted (or missing): the copies become normal shapes (link removed).
 *   - A new shape that carries a link but is not a rigid image of the original (e.g. the result of offset or a
 *     boolean operation on a copy) loses the link.
 * Keeping copies in step is done only in Rust (linkedcopies.rs, through editor/linkRust.ts); here are the small
 * helpers the window uses (marking, unlinking, matrices). Tests in tests/linkedCopies.test.ts and tests/linkRust.test.ts.
 */
import { makeRectPoints, rotateShape, scaleShape, translateShape, type Pt } from "./shapeTransform.ts";

/** Affine 2D transform: x' = a·x + c·y + e, y' = b·x + d·y + f (rigid: [[a,c],[b,d]] is a rotation or a reflection) */
export type Mat = [number, number, number, number, number, number];

export const IDENT: Mat = [1, 0, 0, 1, 0, 0];

const tidy = (v: number) => (Math.abs(v) < 1e-12 ? 0 : v);

/** p ∘ q (first q, then p) */
export function compose(p: Mat, q: Mat): Mat {
  return [
    tidy(p[0] * q[0] + p[2] * q[1]), tidy(p[1] * q[0] + p[3] * q[1]),
    tidy(p[0] * q[2] + p[2] * q[3]), tidy(p[1] * q[2] + p[3] * q[3]),
    p[0] * q[4] + p[2] * q[5] + p[4], p[1] * q[4] + p[3] * q[5] + p[5]
  ];
}

export function invert(m: Mat): Mat {
  const det = m[0] * m[3] - m[1] * m[2];
  const a = m[3] / det, b = -m[1] / det, c = -m[2] / det, d = m[0] / det;
  return [tidy(a), tidy(b), tidy(c), tidy(d), -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])];
}

export function applyPt(m: Mat, p: Pt): Pt {
  return { x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] };
}

/** Is this shape a linked copy? */
export function isLinked(s: any): boolean {
  return !!s && !!s.link && typeof s.link.of === "string";
}

/** Points that pin down where a shape lies, in a fixed order (same order before and after move/turn/mirror) */
export function controlPoints(s: any): Pt[] {
  switch (s?.type) {
    case "polyline":
    case "image":
      return Array.isArray(s.points) ? s.points : [];
    case "circle":
      return [{ x: s.x, y: s.y }];
    case "arc":
      return [{ x: s.x, y: s.y }, { x: s.x + s.w, y: s.y + s.h }, { x: s.midX, y: s.midY }];
    case "rect":
      return makeRectPoints(s.x, s.y, s.x + s.w, s.y + s.h);
    default:
      return [{ x: s?.x ?? 0, y: s?.y ?? 0 }, { x: (s?.x ?? 0) + (s?.w ?? 0), y: (s?.y ?? 0) + (s?.h ?? 0) }];
  }
}

/** Move/turn/mirror a shape in place with a rigid transform – with the same functions the editor uses */
export function applyRigid(s: any, m: Mat) {
  const mirror = m[0] * m[3] - m[1] * m[2] < 0;
  const ang = mirror ? Math.atan2(-m[1], -m[0]) : Math.atan2(m[1], m[0]);
  if (mirror) scaleShape(s, 0, 0, -1, 1);
  if (Math.abs(ang) > 1e-12) rotateShape(s, 0, 0, ang);
  if (m[4] || m[5]) translateShape(s, m[4], m[5]);
}

/** Mark freshly made copies (clones of `sources`, same order) as linked: a copy of a copy links to the same original */
export function linkClones(sources: any[], clones: any[]) {
  clones.forEach((c, i) => {
    const s = sources[i];
    if (!s) return;
    delete c.linkFrame; delete c.gen; delete c.ngOut;
    c.link = { of: isLinked(s) ? s.link.of : s.id };
  });
}

/** Remove links (copies become normal shapes). Returns how many */
export function unlinkShapes(list: any[]): number {
  let n = 0;
  for (const s of list) if (s && s.link) { delete s.link; n++; }
  return n;
}

/** Remove link data from shapes that leave the drawing in another form (split pieces, other side …) */
export function stripLinks(list: any[]) {
  for (const s of list) if (s) { delete s.link; delete s.linkFrame; }
}

/** Ids of originals that copies in these lists refer to */
export function referencedIds(lists: any[][]): Set<string> {
  const out = new Set<string>();
  for (const l of lists) for (const s of l) if (isLinked(s)) out.add(s.link.of);
  return out;
}

export interface SyncResult {
  /** a copy was changed in a way that is not allowed (it was rebuilt from the original) */
  blocked: number;
  /** copies that became normal shapes because their original is gone */
  orphaned: number;
  /** something in `shapes` changed */
  changed: boolean;
}

