// 3D body from the sketch: TypeScript (src/editor/body3d.ts) and Rust (src-tauri/src/body3d.rs) must give the same slabs,
// volume, top and milling plan. This test pins the TypeScript answers in tests/fixtures/body3d-cases.json.gz;
// `cargo test same_bodies` runs the same steps in Rust. After a wanted change: UPDATE_FIXTURES=1 node --test tests/body3dRust.test.ts
import { near } from "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { MultiPolygon } from "polygon-clipping";
import { millPlan, topOf, volume, type EvalFeat, type Edge } from "../src/editor/body3d.ts";
import { slabs } from "./camParts.ts";
import { featsForRust } from "../src/editor/body3dRust.ts";

const bodySummary = (feats: EvalFeat[]) => JSON.parse(JSON.stringify({ slabs: slabs(feats), volume: volume(feats), top: topOf(feats), plan: millPlan(feats) }));

const file = new URL("./fixtures/body3d-cases.json.gz", import.meta.url);
const rect = (x0: number, y0: number, x1: number, y1: number): MultiPolygon => [[[[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]];
const ring = (cx: number, cy: number, r: number, n: number): MultiPolygon => [[[...Array.from({ length: n }, (_, i) => [cx + r * Math.cos((2 * Math.PI * i) / n), cy + r * Math.sin((2 * Math.PI * i) / n)] as [number, number]), [cx + r, cy]]]];
const withHole = (o: MultiPolygon, h: MultiPolygon): MultiPolygon => [[o[0][0], [...h[0][0]].reverse()]];
const join = (region: MultiPolygon, z0: number, z1: number, edge?: Edge): EvalFeat => ({ op: "join", z0, z1, region, ...(edge ? { edge } : {}) });
const cut = (region: MultiPolygon, z0: number, z1: number, edge?: Edge): EvalFeat => ({ op: "cut", z0, z1, region, ...(edge ? { edge } : {}) });

test("3D body: pinned result for Rust (body3d-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, feats: EvalFeat[]) => cases.push({ name, job: { feats: featsForRust(feats) }, want: bodySummary(feats) });
  const plate = rect(0, 0, 60, 40);
  add("plate", [join(plate, 0, 6)]);
  add("pocket from the top", [join(plate, 0, 10), cut(rect(20, 10, 40, 30), 6, 10)]);
  add("through hole", [join(plate, 0, 6), cut(ring(30, 20, 5, 24), 0, 6)]);
  add("order counts: hole, then filled", [join(plate, 0, 6), cut(rect(10, 10, 20, 20), 0, 6), join(rect(12, 12, 18, 18), 0, 6)]);
  add("raised boss", [join(plate, 0, 6), join(ring(30, 20, 8, 24), 6, 10)]);
  add("pocket with an island", [join(plate, 0, 10), cut(rect(10, 5, 50, 35), 4, 10), join(rect(25, 15, 35, 25), 4, 10)]);
  add("two pocket depths", [join(plate, 0, 12), cut(rect(5, 5, 55, 35), 8, 12), cut(rect(15, 12, 30, 28), 3, 12)]);
  add("hollow under material", [join(plate, 0, 4), join(rect(-5, -5, 65, 45), 6, 8)]);
  add("chamfer on top", [join(plate, 0, 6, { kind: "chamfer", size: 1.5 })]);
  add("round on top", [join(plate, 0, 6, { kind: "round", size: 2 })]);
  add("chamfered hole", [join(plate, 0, 6), cut(ring(30, 20, 6, 20), 0, 6, { kind: "chamfer", size: 1 })]);
  add("chamfer lower than the top", [join(plate, 0, 10), join(rect(20, 10, 40, 30), 10, 14), cut(rect(5, 5, 15, 15), 4, 10, { kind: "chamfer", size: 1 })]);
  add("plate with a hole in the region", [join(withHole(plate, rect(25, 15, 35, 25)), 0, 5)]);
  add("downwards step", [join(plate, 0, -5)]);
  add("nothing", []);
  add("zero height and empty region", [join(plate, 3, 3), join([], 0, 5)]);
  // limit cases (found with a fault check on body3d.rs)
  add("two equal plates stacked", [join(plate, 0, 5), join(plate, 5, 10)]);
  add("pocket with a through hole in it", [join(plate, 0, 10), cut(rect(10, 5, 50, 35), 6, 10), cut(ring(30, 20, 4, 16), 0, 10)]);
  add("first step above the bottom", [join(ring(30, 20, 8, 24), 4, 8), join(plate, 0, 4)]);
  add("plate with a hole, chamfer on top", [join(withHole(plate, rect(25, 15, 35, 25)), 0, 5, { kind: "chamfer", size: 1 })]);
  add("chamfered hole reaching over the surface", [join(plate, 0, 10), join(rect(20, 10, 40, 30), 10, 14), cut(ring(8, 20, 3, 16), 4, 14, { kind: "chamfer", size: 1 })]);
  add("chamfered hole near the edge", [join(plate, 0, 6), cut(ring(3.5, 20, 2.5, 16), 0, 6, { kind: "chamfer", size: 1 })]);
  add("chamfer almost as tall as the plate", [join(plate, 0, 6, { kind: "chamfer", size: 5.5 })]);
  add("triangle plate", [join([[[[0, 0], [40, 0], [20, 30], [0, 0]]]], 0, 4)]);
  add("round in a hole", [join(plate, 0, 6), cut(ring(30, 20, 6, 20), 0, 6, { kind: "round", size: 1.5 })]);

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
