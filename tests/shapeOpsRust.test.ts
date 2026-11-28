// Combining, splitting, welding and tiling shapes: TypeScript (combine, splitByLines, weldAndScore and tileShapes in
// src/editor/shapeOps.ts) and Rust (src-tauri/src/shapeops.rs) must give the same result – removed shapes, new contours
// point for point, outside/inside, open/closed, grouped, score lines, properties taken over – for union, subtract and
// intersect of rectangles, circles, polylines, groups with holes, for splitting with lines, arcs and polylines, for
// welding stacked parts with the score lines where one lies over another, and for tiles: parts copied whole into a tile,
// areas and open lines cut at the tile borders, also when nothing overlaps, a line does not cut through or a line runs
// along a border.
// Pinned in fixtures/shapeops-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test shape_ops
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { combine, splitByLines, weldAndScore, tileShapes, type BoolOp } from "../src/editor/shapeOps.ts";
import { opSummary, tileSummary } from "../src/editor/shapeOpsRust.ts";
import { updatePolylineBounds } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/shapeops-cases.json.gz", import.meta.url);
let n = 0;
const id = () => "s" + ++n;
const rect = (x: number, y: number, w: number, h: number, more: Record<string, unknown> = {}) => ({ id: id(), type: "rect", x, y, w, h, rotation: 0, millingMode: "outside", ...more });
const circle = (x: number, y: number, r: number, more: Record<string, unknown> = {}) => ({ id: id(), type: "circle", x, y, w: r, h: r, rotation: 0, ...more });
const poly = (pts: [number, number][], closed = true, more: Record<string, unknown> = {}) => ({ id: id(), type: "polyline", points: pts.map(([x, y]) => ({ x, y })), closed, x: 0, y: 0, w: 0, h: 0, rotation: 0, ...more });
const line = (x: number, y: number, w: number, h: number) => ({ id: id(), type: "line", x, y, w, h, rotation: 0 });
const arc = (x: number, y: number, w: number, h: number, more: Record<string, unknown>) => ({ id: id(), type: "arc", x, y, w, h, rotation: 0, ...more });
// polyline with its real bounds (tiles look at the bounds)
const polyB = (pts: [number, number][], closed = true, more: Record<string, unknown> = {}) => { const p = poly(pts, closed, more); updatePolylineBounds(p); return p; };

test("shape operations: pinned result for Rust (shapeops-cases.json.gz)", () => {
  const cases: { name: string; job: { op: string; shapes: unknown[] }; want: unknown }[] = [];
  type More = { w?: number; h?: number; scoreExtra?: Record<string, unknown> };
  const add = (name: string, op: BoolOp | "split" | "weld" | "tiles", shapes: any[], more: More = {}) => {
    let want: unknown;
    try {
      const r = op === "split" ? opSummary(splitByLines(shapes)) : op === "weld" ? opSummary(weldAndScore(shapes, more.scoreExtra ?? {}))
        : op === "tiles" ? tileSummary(tileShapes(shapes, more.w ?? 0, more.h ?? 0), shapes) : opSummary(combine(op, shapes));
      want = JSON.parse(JSON.stringify(r));
    } catch (e) { want = { err: String((e as Error).message) }; }
    cases.push({ name, job: JSON.parse(JSON.stringify({ op, shapes, ...more })), want });
  };
  for (const op of ["union", "subtract", "intersect"] as BoolOp[]) {
    add(`${op} two rects`, op, [rect(0, 0, 100, 60, { toolId: "t1", millingDepth: -3 }), rect(50, 30, 100, 60, { laserLayerId: "L2" })]);
    add(`${op} rect and circle`, op, [rect(0, 0, 100, 100), circle(100, 50, 40, { source: "x.dxf" })]);
    add(`${op} star polyline`, op, [poly([[0, 0], [80, 10], [40, 90]]), poly([[20, 20], [100, 40], [60, 100], [10, 70]])]);
    add(`${op} group with hole`, op, [rect(0, 0, 200, 200, { groupId: "g1" }), rect(50, 50, 100, 100, { groupId: "g1" }), circle(170, 170, 60)]);
    add(`${op} three parts`, op, [rect(0, 0, 50, 50), rect(30, 30, 50, 50), rect(60, 0, 50, 50)]);
    add(`${op} apart`, op, [rect(0, 0, 10, 10), rect(100, 100, 10, 10)]);
  }
  add("union only one part", "union", [rect(0, 0, 10, 10, { groupId: "g" }), rect(5, 5, 10, 10, { groupId: "g" })]);
  add("subtract same size", "subtract", [rect(0, 0, 50, 50), rect(0, 0, 50, 50)]);
  add("union with open line", "union", [rect(0, 0, 50, 50), line(0, 0, 80, 80), rect(40, 40, 50, 50)]);
  add("split rect by line", "split", [rect(0, 0, 100, 60), line(50, -10, 0, 80)]);
  add("split circle by two lines", "split", [circle(0, 0, 50), line(-60, 0, 120, 0), line(0, -60, 0, 120)]);
  add("split by polyline", "split", [rect(0, 0, 100, 100), poly([[-10, 30], [50, 70], [110, 30]], false)]);
  add("split by arc", "split", [rect(0, 0, 100, 100), arc(50, 0, 0, 0, { cx: 50, cy: 50, r: 60, start: 0, sweep: Math.PI })]);
  add("split not through", "split", [rect(0, 0, 100, 60), line(10, 10, 20, 0)]);
  add("split without line", "split", [rect(0, 0, 100, 60), rect(10, 10, 20, 20)]);
  add("split only lines", "split", [line(0, 0, 10, 10)]);
  add("split group with hole", "split", [rect(0, 0, 200, 200, { groupId: "g2" }), rect(50, 50, 100, 100, { groupId: "g2" }), line(100, -10, 0, 220)]);
  // welding: later = on top; score lines where a part lies over one below and is not hidden by a higher one
  const mark = { laserLayerId: "mark", millingDepth: -0.3 };
  add("weld two rects", "weld", [rect(0, 0, 100, 60), rect(50, 30, 100, 60)], { scoreExtra: { millingDepth: -0.3 } });
  add("weld three stacked", "weld", [rect(0, 0, 100, 100, { toolId: "t1" }), rect(40, 40, 100, 100), rect(70, 0, 60, 60)], { scoreExtra: mark });
  add("weld rect and circle", "weld", [circle(50, 50, 40, { source: "a.svg" }), rect(50, 20, 100, 60)], { scoreExtra: mark });
  add("weld inside on top", "weld", [rect(0, 0, 200, 200), rect(50, 50, 50, 50)], { scoreExtra: mark });
  add("weld inside below", "weld", [rect(50, 50, 50, 50), rect(0, 0, 200, 200)], { scoreExtra: mark });
  add("weld group with hole", "weld", [rect(0, 0, 200, 200, { groupId: "g3" }), rect(50, 50, 100, 100, { groupId: "g3" }), rect(100, 100, 150, 30)], { scoreExtra: mark });
  add("weld stars", "weld", [polyB([[0, 0], [80, 10], [40, 90]]), polyB([[20, 20], [100, 40], [60, 100], [10, 70]]), circle(60, 40, 15)], { scoreExtra: mark });
  add("weld apart", "weld", [rect(0, 0, 10, 10), rect(100, 100, 10, 10)], { scoreExtra: mark });
  add("weld only one part", "weld", [rect(0, 0, 10, 10, { groupId: "g4" }), rect(5, 5, 10, 10, { groupId: "g4" })], { scoreExtra: mark });
  add("weld with open line", "weld", [rect(0, 0, 50, 50), line(0, 0, 80, 80), rect(40, 40, 50, 50)], { scoreExtra: { toolId: "t9", millingDepth: null } });
  add("weld edge on edge", "weld", [rect(0, 0, 50, 50), rect(50, 0, 50, 50), rect(25, 25, 50, 50)], { scoreExtra: mark });
  add("weld rotated", "weld", [rect(0, 0, 80, 40, { rotation: 30 }), rect(30, 10, 60, 60, { rotation: -15 })], { scoreExtra: mark });
  // tiles (sizes in world pixels)
  add("tiles big rect", "tiles", [rect(0, 0, 300, 200, { toolId: "t2", millingDepth: -4 })], { w: 100, h: 100 });
  add("tiles exact fit", "tiles", [rect(0, 0, 200, 100)], { w: 100, h: 100 });
  add("tiles whole parts", "tiles", [rect(5, 5, 30, 30), rect(120, 10, 40, 40, { groupId: "g5" }), circle(140, 70, 10, { groupId: "g5" }), rect(80, 80, 60, 60), circle(150, 150, 50, { groupId: "g6" })], { w: 100, h: 100 });
  add("tiles circle", "tiles", [circle(100, 100, 90)], { w: 60, h: 80 });
  add("tiles group with hole", "tiles", [rect(0, 0, 200, 200, { groupId: "g7", laserLayerId: "cut" }), circle(100, 100, 50, { groupId: "g7" })], { w: 120, h: 70 });
  add("tiles open lines", "tiles", [line(0, 0, 250, 130), polyB([[10, 150], [90, 10], [140, 160], [240, 20]], false, { millingMode: "pocket" }), polyB([[0, 50], [250, 50]], false, { millingMode: "" })], { w: 100, h: 100 });
  add("tiles line on a border", "tiles", [rect(0, 0, 200, 200), line(100, 0, 0, 200), line(0, 100, 200, 0)], { w: 100, h: 100 });
  add("tiles through a corner", "tiles", [rect(0, 0, 200, 200), line(0, 0, 200, 200), polyB([[100, 0], [100, 100], [200, 100]], false)], { w: 100, h: 100 });
  add("tiles arc", "tiles", [rect(0, 0, 200, 120), arc(100, 0, 0, 0, { cx: 100, cy: 60, r: 55, start: 0, sweep: Math.PI * 1.5 })], { w: 90, h: 90 });
  add("tiles with image", "tiles", [{ id: id(), type: "image", x: -100, y: -100, w: 400, h: 300, rotation: 0 }, rect(0, 0, 120, 120)], { w: 100, h: 100 });
  add("tiles with a small image", "tiles", [{ id: id(), type: "image", x: 10, y: 10, w: 50, h: 40, rotation: 0 }, rect(0, 0, 150, 90)], { w: 100, h: 100 });
  add("tiles nothing", "tiles", [], { w: 100, h: 100 });
  add("tiles zero size", "tiles", [rect(0, 0, 100, 100)], { w: 0, h: 100 });
  add("tiles too many", "tiles", [rect(0, 0, 2100, 2100)], { w: 100, h: 100 });
  add("tiles star", "tiles", [polyB([[0, 0], [180, 30], [90, 190], [40, 120]]), polyB([[60, 40], [120, 50], [90, 110]])], { w: 70, h: 70 });
  add("tiles rotated rect", "tiles", [rect(20, 20, 160, 60, { rotation: 40 })], { w: 80, h: 80 });
  assert.ok(cases.length >= 50);
  assert.ok(cases.some(c => (c.want as { scores?: number }).scores! > 1));
  assert.ok(cases.some(c => JSON.stringify(c.want).includes('"copy"')) && cases.some(c => JSON.stringify(c.want).includes('"grouped":true}')));
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
