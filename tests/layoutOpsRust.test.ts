// Text on a path and arrays are calculated only in Rust (src-tauri/src/layoutops.rs; src/editor/textOnPath.ts and
// arrayGeom.ts ask the WebAssembly). Pinned in tests/fixtures/layoutops-cases.json.gz while TypeScript did it too;
// `cargo test same_layout` compares as well.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/layoutOpsRust.test.ts
import { near } from "./rustGen.ts"; // loads the WebAssembly (layout is calculated only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { layoutOnPath, orientPath, type Glyph, type OnPathOptions } from "../src/editor/textOnPath.ts";
import { gridOffsets, gridStep, polarPlacements } from "../src/editor/arrayGeom.ts";
import { glyphsForRust, gridSummary, onPathSummary, polarSummary } from "../src/editor/layoutOpsRust.ts";
import { MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/layoutops-cases.json.gz", import.meta.url);

type XY = { x: number; y: number };
const P = (list: [number, number][]): XY[] => list.map(([x, y]) => ({ x: x * PX, y: y * PX }));
const rect = (x: number, y: number, w: number, h: number) => P([[x, y], [x + w, y], [x + w, y + h], [x, y + h]]);
const ring = (cx: number, cy: number, r: number, n: number, ccw = true) =>
  P(Array.from({ length: n }, (_, i) => { const a = (ccw ? 1 : -1) * (i / n) * 2 * Math.PI; return [cx + r * Math.cos(a), cy + r * Math.sin(a)] as [number, number]; }));
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v));

// simple "letters": a box with a hole, a bar, an open stroke; a space has no loops
const box = (x0: number, w: number): Glyph => ({ loops: [P([[x0, 0], [x0 + w, 0], [x0 + w, 7], [x0, 7]]), P([[x0 + 1, 2], [x0 + w - 1, 2], [x0 + w - 1, 5], [x0 + 1, 5]])] });
const bar = (x0: number): Glyph => ({ loops: [P([[x0, 0], [x0 + 1, 0], [x0 + 1, 7], [x0, 7]])] });
const stroke = (x0: number): Glyph => ({ loops: [P([[x0, 0], [x0 + 2, 7], [x0 + 4, 0]])], closed: [false] });
const space: Glyph = { loops: [] };
const word = (): Glyph[] => [box(0, 5), bar(6), space, stroke(9), box(14, 4), bar(19.5)];

test("text on a path and arrays: pinned result for Rust (layoutops-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  const tp = (name: string, glyphs: Glyph[], path: XY[], closed: boolean, flip: boolean, more: Partial<OnPathOptions> = {}) => {
    const o: OnPathOptions = { offset: 0, side: "above", anchor: "start", spacing: 0, distance: 0, capHeight: 7 * PX, baseline: 0, ...more };
    add("text: " + name, { op: "textOnPath", glyphs: glyphsForRust(glyphs), path, closed, flip, o }, onPathSummary(layoutOnPath(glyphs, orientPath(path, closed, flip), closed, o)));
  };
  const line = P([[0, 0], [100, 0]]);
  tp("straight line", word(), line, false, false);
  tp("line drawn right to left", word(), P([[100, 0], [0, 0]]), false, false);
  tp("line flipped", word(), line, false, true);
  tp("centred with spacing", word(), line, false, false, { anchor: "center", offset: 50 * PX, spacing: 1.5 * PX });
  tp("at the end, below", word(), line, false, false, { anchor: "end", offset: 100 * PX, side: "below", distance: 2 * PX, baseline: 0.5 * PX });
  tp("runs over the end", word(), P([[0, 0], [15, 0]]), false, false, { offset: 3 * PX });
  tp("starts before the path", word(), line, false, false, { offset: -5 * PX });
  tp("bent polyline", word(), P([[0, 0], [20, 0], [30, 10], [30, 40], [60, 45]]), false, false, { distance: 1 * PX });
  tp("polyline with double points", word(), P([[0, 0], [20, 0], [20, 0], [20, 0], [40, 10]]), false, false);
  tp("circle counter-clockwise", word(), ring(50, 50, 30, 90), true, false);
  tp("circle clockwise", word(), ring(50, 50, 30, 90, false), true, false);
  tp("circle flipped, centred", word(), ring(50, 50, 30, 90), true, true, { anchor: "center", side: "below", distance: 1 * PX });
  tp("circle too small", word(), ring(0, 0, 2, 36), true, false);
  tp("circle with offset beyond one turn", word(), ring(0, 0, 20, 60), true, false, { offset: 200 * PX });
  tp("rectangle with flat top", word(), rect(0, 0, 80, 30), true, false);
  tp("rectangle flipped", word(), rect(0, 0, 80, 30), true, true, { spacing: 0.7 * PX });
  tp("only spaces", [space, space], line, false, false);
  tp("path without length", word(), P([[5, 5], [5, 5]]), false, false);
  tp("one letter", [bar(3)], line, false, false, { anchor: "center", offset: 10 * PX });
  tp("leading space", [space, ...word()], line, false, false, { spacing: 2 * PX });
  tp("negative spacing", word(), ring(0, 0, 25, 72), true, false, { spacing: -0.8 * PX, anchor: "end", offset: 30 * PX });
  // limit cases (found with a fault check on layoutops.rs)
  rect(0, 0, 80, 30).forEach((_, k, r) => tp(`rectangle starting at corner ${k + 1}`, word(), [...r.slice(k), ...r.slice(0, k)], true, false));
  tp("vertical line, a hair to the left", word(), [{ x: 10 * PX, y: 0 }, { x: 10 * PX - 5e-10, y: 50 * PX }], false, false);
  tp("runs over the end of a bent line", word(), P([[0, 0], [8, 0], [12, 4]]), false, false, { offset: 2 * PX });
  tp("double point at the start, text before it", word(), P([[0, 0], [0, 0], [30, 0], [40, 10]]), false, false, { offset: -6 * PX });
  tp("double point at the end, text past it", word(), P([[0, 0], [10, 0], [15, 5], [15, 5]]), false, false, { offset: 4 * PX });
  {
    const o = (x0: number): Glyph => ({ loops: [ring(x0 + 3, 3.5, 3, 60), ring(x0 + 3, 3.5, 1.8, 48, false)] });
    tp("round letters", [o(0), o(7), bar(14), o(16)], ring(50, 50, 30, 90), true, false, { spacing: 0.4 * PX });
    // the same letters, but each loop starts at its left end and runs in small steps to the right
    const left = (g: Glyph): Glyph => ({ loops: g.loops.map(l => [...l.slice(l.length / 2), ...l.slice(0, l.length / 2)]) });
    tp("round letters starting left", [left(o(0)), left(o(7)), bar(14), left(o(16))], line, false, false);
  }
  tp("above with a baseline", word(), line, false, false, { distance: 1.5 * PX, baseline: 0.7 * PX });
  tp("letter as long as a closed square", [{ loops: [P([[0, 0], [40, 0], [40, 3], [0, 3]])] }], P([[0, 0], [10, 0], [10, 10], [0, 10]]), true, false);

  const gr = (name: string, spacing: "gap" | "pitch", sizeX: number, sizeY: number, gapX: number, gapY: number, cols: number, rows: number) =>
    add("grid: " + name, { op: "grid", spacing, sizeX, sizeY, gapX, gapY, cols, rows }, gridSummary(gridOffsets(cols, rows, gridStep(spacing, sizeX, gapX), gridStep(spacing, sizeY, gapY))));
  gr("3 x 2 with gap", "gap", 40 * PX, 20 * PX, 5 * PX, 3 * PX, 3, 2);
  gr("4 x 4 by pitch", "pitch", 40 * PX, 20 * PX, 50 * PX, 25 * PX, 4, 4);
  gr("one only", "gap", 40 * PX, 20 * PX, 5 * PX, 5 * PX, 1, 1);
  gr("negative gap", "gap", 10 * PX, 10 * PX, -12 * PX, -3.3 * PX, 2, 3);
  gr("one row", "pitch", 7.5 * PX, 1, 9.1 * PX, 0, 6, 1);

  const po = (name: string, count: number, cx: number, cy: number, from: XY, totalDeg: number) =>
    add("polar: " + name, { op: "polar", count, cx, cy, from, totalRad: (totalDeg * Math.PI) / 180 }, polarSummary(polarPlacements(count, cx, cy, from, (totalDeg * Math.PI) / 180)));
  po("full circle of 8", 8, 50 * PX, 50 * PX, { x: 50 * PX, y: 80 * PX }, 360);
  po("half circle of 5", 5, 0, 0, { x: 30 * PX, y: 0 }, 180);
  po("clockwise 270", 7, 10 * PX, -4 * PX, { x: 33.3 * PX, y: 12.1 * PX }, -270);
  po("one only", 1, 0, 0, { x: 10, y: 10 }, 360);
  po("two on 90", 2, 1, 2, { x: 3, y: 4 }, 90);
  po("many", 72, 100 * PX, 100 * PX, { x: 100 * PX, y: 160 * PX }, 360);
  po("clockwise full circle", 6, 0, 0, { x: 20 * PX, y: 0 }, -360);

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
