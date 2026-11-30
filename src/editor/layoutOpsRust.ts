/**
 * PLATZIEREN IN RUST (src-tauri/src/layoutops.rs, Befehl layout_check)
 *
 * Text auf Pfad und Anordnen (Raster, Kreis) rechnet in der App Rust (dialogCalc in textOnPathTool.ts/editTools.ts);
 * ohne Rust rechnet das TypeScript dieselbe Zusammenfassung. Die Zusammenfassungen hier nutzt auch der Zwillings-Test
 * (tests/layoutOpsRust.test.ts).
 */
import type { Glyph, OnPathResult } from "./textOnPath.ts";
import type { Offset, PolarPlacement } from "./arrayGeom.ts";

interface XY { x: number; y: number }
const xy = (p: XY) => ({ x: p.x, y: p.y });

export const glyphsForRust = (g: Glyph[]) => g.map(q => ({ loops: q.loops.map(l => l.map(xy)), ...(q.closed ? { closed: [...q.closed] } : {}) }));
export const onPathSummary = (r: OnPathResult) => ({
  loops: r.loops.map(l => ({ closed: l.closed, pts: l.pts.map(xy) })), textLength: r.textLength, pathLength: r.pathLength, overflow: r.overflow
});
export const gridSummary = (r: Offset[]) => r.map(o => ({ col: o.col, row: o.row, dx: o.dx, dy: o.dy }));
export const polarSummary = (r: PolarPlacement[]) => r.map(o => ({ index: o.index, angle: o.angle, dx: o.dx, dy: o.dy }));
