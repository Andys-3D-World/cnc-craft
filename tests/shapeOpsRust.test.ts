// Combining, splitting, welding, tiling, rounding and pattern-filling shapes are calculated only in Rust
// (src-tauri/src/shapeops.rs; combine, splitByLines, weldAndScore, tileShapes, roundCorners and patternFill in
// src/editor/shapeOps.ts ask the WebAssembly and build the shapes from the answer). Pinned while TypeScript did it too; the result must stay the same – removed shapes, new contours
// point for point, outside/inside, open/closed, grouped, score lines, properties taken over – for union, subtract and
// intersect of rectangles, circles, polylines, groups with holes, for splitting with lines, arcs and polylines, for
// welding stacked parts with the score lines where one lies over another, and for tiles: parts copied whole into a tile,
// areas and open lines cut at the tile borders, also when nothing overlaps, a line does not cut through or a line runs
// along a border; rounded and chamfered corners (radius cut down on short edges, round outlines left alone, tabs and
// curves reset) and pattern fills (copies in a grid, brick rows, clipped at the edge, groups as motif, every error).
// Pinned in fixtures/shapeops-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test shape_ops
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { combine, splitByLines, weldAndScore, tileShapes, roundCorners, patternFill, type BoolOp, type PatternOptions } from "../src/editor/shapeOps.ts";
import { near, rust } from "./rustGen.ts"; // loads the WebAssembly (the shape operations are calculated only in Rust)
import { forRust, opSummary, opFromSummary, opSumUsable, type OpSum, tileSummary, tilesFromSummary, tileSumUsable, type TileSum, filletSummary, patternSummary, patternPlanUsable, patternFromPlan, type PatternPlanSum, applyFillet, filletUsable, type FilletRow } from "../src/editor/shapeOpsRust.ts";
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
  type More = { w?: number; h?: number; scoreExtra?: Record<string, unknown>; r?: number; chamfer?: boolean; o?: PatternOptions };
  const add = (name: string, op: BoolOp | "split" | "weld" | "tiles" | "fillet" | "pattern", shapes: any[], more: More = {}) => {
    const job = JSON.parse(JSON.stringify({ op, shapes, ...more }));  // before: rounding corners changes the shapes
    let want: unknown;
    try {
      const r = op === "split" ? opSummary(splitByLines(shapes)) : op === "weld" ? opSummary(weldAndScore(shapes, more.scoreExtra ?? {}))
        : op === "tiles" ? tileSummary(tileShapes(shapes, more.w ?? 0, more.h ?? 0), shapes)
        : op === "fillet" ? filletSummary(shapes, shapes.map(s => roundCorners(s, more.r ?? 0, !!more.chamfer)))
        : op === "pattern" ? patternSummary(patternFill(shapes, more.o!)) : opSummary(combine(op, shapes));
      want = JSON.parse(JSON.stringify(r));
    } catch (e) { want = { err: String((e as Error).message) }; }
    cases.push({ name, job, want });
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
  // rounding and chamfering corners (radius in world pixels)
  const tri = () => polyB([[0, 0], [100, 0], [40, 80]]);
  const starPts = (): [number, number][] => Array.from({ length: 10 }, (_, k) => { const a = Math.PI / 2 + k * Math.PI / 5, rr = k % 2 ? 20 : 50; return [rr * Math.cos(a), rr * Math.sin(a)] as [number, number]; });
  add("fillet rect", "fillet", [rect(0, 0, 100, 60)], { r: 10 });
  add("chamfer rect", "fillet", [rect(0, 0, 100, 60)], { r: 10, chamfer: true });
  add("fillet triangle and star", "fillet", [tri(), polyB(starPts())], { r: 6 });
  add("chamfer star", "fillet", [polyB(starPts())], { r: 4, chamfer: true });
  add("fillet big radius on short edges", "fillet", [rect(0, 0, 10, 8), polyB([[0, 0], [30, 0], [30, 4], [0, 4]])], { r: 40 });
  add("fillet round outline unchanged", "fillet", [polyB(Array.from({ length: 36 }, (_, k) => [50 * Math.cos(k * Math.PI / 18), 50 * Math.sin(k * Math.PI / 18)] as [number, number]))], { r: 5 });
  add("fillet open line unchanged", "fillet", [polyB([[0, 0], [50, 0], [50, 50]], false)], { r: 5 });
  add("fillet tabs and curves reset", "fillet", [polyB([[0, 0], [80, 0], [80, 80], [0, 80]], true, { tabMode: "manual", tabPts: [{ x: 40, y: 0 }], bez: [{ x: 0, y: 0 }] })], { r: 8 });
  add("fillet double point", "fillet", [polyB([[0, 0], [60, 0], [60, 0], [60, 40], [0, 40]])], { r: 5 });
  add("fillet tiny radius", "fillet", [rect(0, 0, 50, 50)], { r: 0.000001 });
  // pattern fill: biggest closed part is the area, the rest the motif
  const pat = (gapX: number, gapY: number, brick = false, clip = false): PatternOptions => ({ gapX, gapY, brick, clip });
  add("pattern circles", "pattern", [rect(0, 0, 200, 100, { toolId: "t3" }), circle(500, 500, 10, { millingMode: "pocket" })], { o: pat(5, 5) });
  add("pattern circles brick", "pattern", [rect(0, 0, 200, 100), circle(500, 500, 10)], { o: pat(5, 5, true) });
  add("pattern circles clipped", "pattern", [rect(0, 0, 200, 100), circle(500, 500, 10)], { o: pat(3, 3, true, true) });
  add("pattern group motif", "pattern", [circle(100, 100, 90), rect(300, 300, 20, 10, { groupId: "m1" }), circle(310, 305, 3, { groupId: "m1" })], { o: pat(4, 4, false, true) });
  add("pattern star in a ring", "pattern", [circle(0, 0, 120, { groupId: "a1" }), circle(0, 0, 50, { groupId: "a1" }), polyB(starPts().map(([x, y]) => [x * 0.3 + 400, y * 0.3]))], { o: pat(2, 2, true, true) });
  add("pattern line motif", "pattern", [rect(0, 0, 120, 120), line(300, 300, 20, 0)], { o: pat(5, 5) });
  add("pattern motif too big", "pattern", [rect(0, 0, 50, 50), rect(200, 200, 300, 300)], { o: pat(1, 1) });
  add("pattern too many", "pattern", [rect(0, 0, 400, 400), circle(1000, 1000, 1)], { o: pat(0, 0) });
  add("pattern too small", "pattern", [rect(0, 0, 100, 100), circle(1000, 1000, 0.1)], { o: pat(0, 0) });
  add("pattern only one part", "pattern", [rect(0, 0, 100, 100)], { o: pat(5, 5) });
  add("pattern only lines", "pattern", [line(0, 0, 10, 10), line(50, 50, 10, 0)], { o: pat(5, 5) });
  assert.ok(cases.length >= 70);
  assert.ok(cases.some(c => (c.want as { scores?: number }).scores! > 1));
  assert.ok(cases.some(c => JSON.stringify(c.want).includes('"copy"')) && cases.some(c => JSON.stringify(c.want).includes('"grouped":true}')));
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});

// In the app the new shapes are built from Rust's summary (opFromSummary); built from the TypeScript summary they must be the
// same shapes the TypeScript made – points, mode, properties, score lines – and the same groups (new group ids).
test("shape operations: shapes rebuilt from the summary are the ones the TypeScript made", () => {
  const strip = (x: any) => { const { id: _i, groupId: _g, ...rest } = x; return rest; };
  const groups = (list: any[]) => { const m = new Map<string, number>(); return list.map(x => x.groupId === undefined ? -1 : (m.has(x.groupId) ? m.get(x.groupId)! : (m.set(x.groupId, m.size), m.size - 1))); };
  const check = (name: string, sel: any[], r: ReturnType<typeof combine>) => {
    const sum = JSON.parse(JSON.stringify(opSummary(r))) as OpSum;
    assert.ok(opSumUsable(sum, sel), name + ": usable");
    const b = opFromSummary(sum, sel);
    assert.equal(b.error, r.error, name);
    assert.deepEqual(b.remove, r.remove, name + ": removed shapes");
    assert.deepEqual(b.add.map(strip), JSON.parse(JSON.stringify(r.add.map(strip))), name + ": new shapes");
    assert.deepEqual(groups(b.add), groups(r.add), name + ": groups");
    assert.equal(b.scores, r.scores, name + ": score lines");
  };
  for (const op of ["union", "subtract", "intersect"] as BoolOp[]) {
    const sel = [rect(0, 0, 200, 200, { groupId: "g1", toolId: "t1" }), rect(50, 50, 100, 100, { groupId: "g1" }), circle(170, 170, 60), rect(300, 0, 40, 40), rect(320, 20, 40, 40)];
    check(op + " with holes", sel, combine(op, sel));
    const apart = [rect(0, 0, 10, 10), rect(100, 100, 10, 10)];
    check(op + " apart", apart, combine(op, apart));
  }
  const frame = [rect(0, 0, 100, 100, { groupId: "f", laserLayerId: "L1" }), rect(20, 20, 60, 60, { groupId: "f" }), poly([[-10, 50], [110, 50]], false)];
  check("split a frame", frame, splitByLines(frame));
  const lone = [rect(0, 0, 10, 10)];
  check("split nothing", lone, splitByLines(lone));
  const stack = [rect(0, 0, 100, 60, { millingDepth: -3 }), rect(50, 30, 100, 60), circle(60, 40, 30)];
  check("weld three", stack, weldAndScore(stack, { laserLayerId: "S", millingDepth: -0.3 }));
  // an answer that names a shape outside the selection is not used
  assert.equal(opSumUsable({ remove: ["nope"], add: [] }, stack), false);
});

// Rounding corners in the app takes over Rust's rows (applyFillet); taken over from the TypeScript rows the shapes must be exactly
// the ones roundCorners made – rectangles turned into polylines, points, bounds, curves and tabs reset, untouched shapes untouched.
test("round corners: taking over the rows gives the shapes roundCorners made", () => {
  const sets: [string, any[], number, boolean][] = [
    ["rect", [rect(0, 0, 100, 60, { toolId: "t" })], 10, false],
    ["chamfer rect", [rect(0, 0, 100, 60)], 10, true],
    ["mixed", [rect(0, 0, 10, 8), polyB([[0, 0], [30, 0], [30, 4], [0, 4]]), circle(0, 0, 20), polyB([[0, 0], [50, 0], [50, 50]], false)], 40, false],
    ["tabs and curves", [polyB([[0, 0], [80, 0], [80, 80], [0, 80]], true, { tabMode: "manual", tabPts: [{ x: 40, y: 0 }], bez: [{ x: 0, y: 0 }] })], 8, false],
    ["tiny radius", [rect(0, 0, 50, 50)], 0.000001, false],
  ];
  for (const [name, sel, r, chamfer] of sets) {
    const a = structuredClone(sel), b = structuredClone(sel);
    const counts = a.map(s => roundCorners(s, r, chamfer));
    const rows = JSON.parse(JSON.stringify(filletSummary(a, counts))) as FilletRow[];
    assert.ok(filletUsable(rows, b), name + ": usable");
    assert.deepEqual(applyFillet(rows, b), counts, name + ": corners");
    assert.deepEqual(b, a, name + ": shapes");
  }
  assert.equal(filletUsable([], [rect(0, 0, 1, 1)]), false);
});

// Tiles in the app are built from Rust's summary (tilesFromSummary); built from the TypeScript summary they must be the tiles
// tileShapes made: whole parts copied with their id (a part of several shapes in one new group), cut pieces as new polylines.
test("tiles: built from the summary they are the tiles tileShapes made", () => {
  const norm = (list: any[], sel: any[]) => {
    const g = new Map<string, number>(), ids = new Set(sel.map(x => x.id));
    return list.map(x => { const { id, groupId, ...rest } = x; return { ...rest, copyId: ids.has(id) ? id : null,
      group: groupId === undefined ? -1 : (g.has(groupId) ? g.get(groupId) : (g.set(groupId, g.size), g.size - 1)) }; });
  };
  const sets: [string, any[], number, number][] = [
    ["big rect", [rect(0, 0, 300, 200, { toolId: "t2", millingDepth: -4 })], 100, 100],
    ["whole parts", [rect(5, 5, 30, 30), rect(120, 10, 40, 40, { groupId: "g5" }), circle(140, 70, 10, { groupId: "g5" }), rect(80, 80, 60, 60), circle(150, 150, 50, { groupId: "g6" })], 100, 100],
    ["group with hole", [rect(0, 0, 200, 200, { groupId: "g7", laserLayerId: "cut" }), circle(100, 100, 50, { groupId: "g7" })], 120, 70],
    ["open lines", [line(0, 0, 250, 130), polyB([[10, 150], [90, 10], [140, 160], [240, 20]], false, { millingMode: "pocket" })], 100, 100],
    ["nothing to tile", [rect(0, 0, 10, 10)], 0, 0],
  ];
  for (const [name, sel, w, h] of sets) {
    const r = tileShapes(sel, w, h);
    const sum = JSON.parse(JSON.stringify(tileSummary(r, sel))) as TileSum;
    assert.ok(tileSumUsable(sum, sel), name + ": usable");
    const b = tilesFromSummary(sum, sel);
    assert.equal(b.error, r.error, name);
    assert.equal(b.tiles.length, r.tiles.length, name + ": tiles");
    b.tiles.forEach((tl, i) => {
      const { shapes: bs, ...bt } = tl, { shapes: rs, ...rt } = r.tiles[i];
      assert.deepEqual(bt, rt, name + ": tile " + i);
      assert.deepEqual(norm(bs, sel), JSON.parse(JSON.stringify(norm(rs, sel))), name + ": shapes of tile " + i);
    });
  }
  assert.equal(tileSumUsable({ tiles: [{ col: 0, row: 0, x0: 0, y0: 0, x1: 1, y1: 1, shapes: [{ copy: "nope", grouped: false }] }] }, []), false);
});

// Pattern fill in the app takes Rust's plan (motif, shift of each whole copy, pieces at the edge – shapeops.rs, plan) and builds the
// copies (patternFromPlan); built from the window's plan they must be the shapes patternFill made, group for group. That Rust's
// plan rebuilds to the pinned result is checked by `cargo test pattern_plan`.
test("pattern fill: built from the plan it is what patternFill made", () => {
  const opt = (gapX: number, gapY: number, brick = false, clip = false): PatternOptions => ({ gapX, gapY, brick, clip });
  const norm = (list: any[]) => { const g = new Map<string, number>(); return list.map(x => { const { id: _i, groupId, ...rest } = x;
    return { ...rest, group: groupId === undefined ? -1 : (g.has(groupId) ? g.get(groupId) : (g.set(groupId, g.size), g.size - 1)) }; }); };
  const sets: [string, any[], PatternOptions][] = [
    ["circles", [rect(0, 0, 200, 100, { toolId: "t3" }), circle(500, 500, 10, { millingMode: "pocket" })], opt(5, 5)],
    ["clipped brick", [rect(0, 0, 200, 100), circle(500, 500, 10)], opt(3, 3, true, true)],
    ["group motif", [circle(100, 100, 90), rect(300, 300, 20, 10, { groupId: "m1" }), circle(310, 305, 3, { groupId: "m1" })], opt(4, 4, false, true)],
    ["ring with hole", [circle(0, 0, 120, { groupId: "a1" }), circle(0, 0, 50, { groupId: "a1" }), polyB([[400, 0], [420, 0], [410, 15]])], opt(2, 2, true, true)],
    ["too big", [rect(0, 0, 50, 50), rect(200, 200, 300, 300)], opt(1, 1)],
    ["one part", [rect(0, 0, 100, 100)], opt(5, 5)],
  ];
  for (const [name, sel, o] of sets) {
    const r = patternFill(sel, o);
    const plan = rust<PatternPlanSum>("shape_ops_check", { job: { op: "pattern", shapes: forRust(sel), o, plan: true } });
    assert.ok(patternPlanUsable(plan, sel), name + ": usable");
    const b = patternFromPlan(plan, sel);
    assert.equal(b.error, r.error, name);
    assert.deepEqual(norm(b.add), JSON.parse(JSON.stringify(norm(r.add))), name + ": shapes");
  }
  assert.equal(patternPlanUsable({ motif: ["nope"], add: [] }, []), false);
});
