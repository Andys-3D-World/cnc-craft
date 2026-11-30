/**
 * STENCIL BRIDGES: keep the inside of a cut-out attached to the sheet.
 *
 * When a ring-shaped area is cut out (the letter O, a frame, a logo), the piece in its middle falls out too.
 * A bridge is a narrow strip of material that is left standing across the cut-out, from the middle piece to the
 * material around it. Geometry only (mm or any other unit), no shapes and no interface – see editTools.ts.
 *
 *   cut-out area = hole contour minus the islands inside it
 *   with bridges = that area minus one straight strip per island (and per extra bridge)
 *
 * Which contours are cut-outs depends on what the outermost contour is:
 *   outerIsPart = true:  outermost = the part (stays), contours inside it = cut-outs, inside those = islands …
 *   outerIsPart = false: outermost = already a cut-out (e.g. only the letters are given), inside it = islands …
 */

export type XY = [number, number];

export interface BridgeOptions {
  width: number;          // width of the bridge
  count: number;          // bridges per island: 1 … 4, spread evenly round the island
  angle: number | null;   // direction of the first bridge in degrees (0 = right, 90 = up); null = the shortest way
  outerIsPart: boolean;
}

export interface Island { loop: number; hole: number }   // indexes into the list of loops

export interface BridgeResult {
  cutouts: { hole: number; islands: number[]; rings: XY[][]; loose: number }[];  // per changed hole: its new cut contours
  bridges: XY[][];        // the strips (4 corners each), for the preview
  bridged: number;        // islands that are attached now
  loose: number;          // islands still loose afterwards (bridge did not reach, e.g. width too small)
}

const area = (r: XY[]) => { let a = 0; for (let i = 0; i < r.length; i++) { const p = r[i], q = r[(i + 1) % r.length]; a += p[0] * q[1] - q[0] * p[1]; } return a / 2; };

export function inside(p: XY, r: XY[]): boolean {
  let c = false;
  for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
    const a = r[i], b = r[j];
    if ((a[1] > p[1]) !== (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) c = !c;
  }
  return c;
}

/** For each loop: the smallest loop that contains it (-1 = none) and how deep it is nested */
export function nesting(loops: XY[][]): { parent: number; depth: number }[] {
  const ar = loops.map(l => Math.abs(area(l)));
  const parent = loops.map((l, i) => {
    let best = -1;
    loops.forEach((o, j) => {
      if (j === i || ar[j] <= ar[i] || !l.length || !inside(l[0], o)) return;
      if (best < 0 || ar[j] < ar[best]) best = j;
    });
    return best;
  });
  return loops.map((_, i) => {
    let d = 0, k = parent[i];
    for (let guard = 0; k >= 0 && guard < loops.length; guard++) { d++; k = parent[k]; }
    return { parent: parent[i], depth: d };
  });
}

/** Pieces of material that fall out with a cut-out: loops lying directly inside a cut-out contour */
export function findIslands(loops: XY[][], outerIsPart: boolean): Island[] {
  const n = nesting(loops);
  const out: Island[] = [];
  n.forEach((v, i) => {
    // cut-outs have odd depth when the outermost loop is the part, even depth when it is a cut-out itself
    const parentIsCutout = v.parent >= 0 && (n[v.parent].depth % 2 === 1) === outerIsPart;
    if (parentIsCutout && loops[i].length >= 3) out.push({ loop: i, hole: v.parent });
  });
  return out;
}

/** Is the outermost level one single contour that holds everything else? Then it is most likely the part */
export function guessOuterIsPart(loops: XY[][]): boolean {
  const n = nesting(loops);
  return n.filter(v => v.depth === 0).length === 1 && n.some(v => v.depth >= 2);
}
