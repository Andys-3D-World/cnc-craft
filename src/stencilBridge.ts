/**
 * STENCIL BRIDGES: keep the inside of a cut-out attached to the sheet.
 *
 * When a ring-shaped area is cut out (the letter O, a frame, a logo), the piece in its middle falls out too.
 * A bridge is a narrow strip of material that is left standing across the cut-out, from the middle piece to the
 * material around it. Geometry only (mm or any other unit), no shapes and no interface – see editTools.ts.
 * Worked out only in Rust (src-tauri/src/stencilbridge.rs); here are the types and the call.
 *
 *   cut-out area = hole contour minus the islands inside it
 *   with bridges = that area minus one straight strip per island (and per extra bridge)
 *
 * Which contours are cut-outs depends on what the outermost contour is:
 *   outerIsPart = true:  outermost = the part (stays), contours inside it = cut-outs, inside those = islands …
 *   outerIsPart = false: outermost = already a cut-out (e.g. only the letters are given), inside it = islands …
 */

import { rustNow } from "./wasm/rustNow.ts";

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

export interface IslandsInfo { islands: Island[]; depth: number[]; outerIsPart: boolean }

/**
 * Loose middle pieces, how deep each loop is nested, and whether the outermost loop is most likely the part (one single
 * outermost loop that holds everything, something at least two levels deep) – only Rust (stencilbridge.rs, WebAssembly).
 * null = no answer.
 */
export function islandsInfo(loops: XY[][], outerIsPart: boolean): IslandsInfo | null {
  const r = rustNow<IslandsInfo>("stencil_islands", { loops, outerIsPart });
  return r && Array.isArray(r.islands) && Array.isArray(r.depth) && typeof r.outerIsPart === "boolean" ? r : null;
}
