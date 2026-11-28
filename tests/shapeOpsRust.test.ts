// Combining and splitting shapes: TypeScript (combine and splitByLines in src/editor/shapeOps.ts) and Rust
// (src-tauri/src/shapeops.rs) must give the same result – removed shapes, new contours point for point, outside/inside,
// grouped, properties taken over – for union, subtract and intersect of rectangles, circles, polylines, groups with
// holes, and for splitting with lines, arcs and polylines, also when nothing overlaps or a line does not cut through.
// Pinned in fixtures/shapeops-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test shape_ops
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { combine, splitByLines, type BoolOp } from "../src/editor/shapeOps.ts";
import { opSummary } from "../src/editor/shapeOpsRust.ts";

const file = new URL("./fixtures/shapeops-cases.json.gz", import.meta.url);
let n = 0;
const id = () => "s" + ++n;
const rect = (x: number, y: number, w: number, h: number, more: Record<string, unknown> = {}) => ({ id: id(), type: "rect", x, y, w, h, rotation: 0, millingMode: "outside", ...more });
const circle = (x: number, y: number, r: number, more: Record<string, unknown> = {}) => ({ id: id(), type: "circle", x, y, w: r, h: r, rotation: 0, ...more });
const poly = (pts: [number, number][], closed = true, more: Record<string, unknown> = {}) => ({ id: id(), type: "polyline", points: pts.map(([x, y]) => ({ x, y })), closed, x: 0, y: 0, w: 0, h: 0, rotation: 0, ...more });
const line = (x: number, y: number, w: number, h: number) => ({ id: id(), type: "line", x, y, w, h, rotation: 0 });
const arc = (x: number, y: number, w: number, h: number, more: Record<string, unknown>) => ({ id: id(), type: "arc", x, y, w, h, rotation: 0, ...more });

test("shape operations: pinned result for Rust (shapeops-cases.json.gz)", () => {
  const cases: { name: string; job: { op: string; shapes: unknown[] }; want: unknown }[] = [];
  const add = (name: string, op: BoolOp | "split", shapes: any[]) => {
    let want: unknown;
    try { want = JSON.parse(JSON.stringify(opSummary(op === "split" ? splitByLines(shapes) : combine(op, shapes)))); } catch (e) { want = { err: String((e as Error).message) }; }
    cases.push({ name, job: { op, shapes: JSON.parse(JSON.stringify(shapes)) }, want });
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
  assert.ok(cases.length >= 20);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
