// 3D-print bodies: TypeScript (src/view3d/solid.ts with earcut, bodyShells in src/editor/body3d.ts) and Rust
// (src-tauri/src/solid.rs, earcut.rs) must make the same triangles. This test pins the TypeScript answers in
// tests/fixtures/solid-cases.json.gz; `cargo test same_solids` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/solidRust.test.ts
import { near } from "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { MultiPolygon } from "polygon-clipping";
import { buildSolid, type SolidPart } from "../src/view3d/solid.ts";
import { bodyShells, type EvalFeat } from "../src/editor/body3d.ts";
import { partsForRust, shellsSummary } from "../src/view3d/solidRust.ts";
import { featsForRust } from "../src/editor/body3dRust.ts";
import { createPolyline, createCircle, MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/solid-cases.json.gz", import.meta.url);
let n = 0;
const P = (l: [number, number][]) => l.map(([x, y]) => ({ x: x * PX, y: y * PX }));
const poly = (l: [number, number][]) => ({ ...createPolyline(P(l), true, "outside"), id: "s" + ++n });
const rect = (x0: number, y0: number, x1: number, y1: number) => poly([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
const circle = (x: number, y: number, r: number) => ({ ...createCircle(x * PX, y * PX, r * PX, "outside"), id: "s" + ++n });
const star = (cx: number, cy: number, r: number, k: number, tips: number) => poly(Array.from({ length: tips * 2 }, (_, i) => {
  const a = (i * Math.PI) / tips, q = i % 2 ? r * k : r; return [cx + q * Math.cos(a), cy + q * Math.sin(a)] as [number, number];
}));
const mrect = (x0: number, y0: number, x1: number, y1: number): MultiPolygon => [[[[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]];

test("3D-print bodies: pinned result for Rust (solid-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const solid = (name: string, parts: SolidPart[]) => cases.push({ name: "solid: " + name, job: { op: "solid", parts: partsForRust(parts) }, want: shellsSummary(buildSolid(parts)) });
  const body = (name: string, feats: EvalFeat[]) => cases.push({ name: "body: " + name, job: { op: "body", feats: featsForRust(feats) }, want: shellsSummary(bodyShells(feats)) });
  solid("plate", [{ kind: "body", value: 4, shapes: [rect(0, 0, 60, 40)] }]);
  solid("plate with a hole", [{ kind: "body", value: 3, shapes: [rect(0, 0, 60, 40), rect(20, 10, 40, 30)] }]);
  solid("plate with many holes", [{ kind: "body", value: 3, shapes: [rect(0, 0, 100, 60), circle(15, 15, 5), circle(15, 45, 5), circle(85, 15, 4), circle(50, 30, 12), rect(70, 35, 90, 50)] }]);
  solid("star (many corners)", [{ kind: "body", value: 2, shapes: [star(50, 50, 40, 0.45, 30)] }]);
  solid("disc with a star hole", [{ kind: "body", value: 5, shapes: [circle(50, 50, 45), star(50, 50, 30, 0.5, 12)] }]);
  solid("recess and raise", [{ kind: "body", value: 6, shapes: [rect(0, 0, 80, 50)] }, { kind: "recess", value: 2, shapes: [rect(10, 10, 40, 40)] },
    { kind: "raise", value: 3, shapes: [circle(60, 25, 8)] }]);
  solid("two recesses overlapping, raise beside", [{ kind: "body", value: 5, shapes: [rect(0, 0, 80, 50)] }, { kind: "recess", value: 2, shapes: [rect(10, 10, 50, 40)] },
    { kind: "recess", value: 4, shapes: [rect(30, 20, 70, 30)] }, { kind: "raise", value: 2, shapes: [rect(70, 40, 100, 60)] }]);
  solid("recess deeper than the body", [{ kind: "body", value: 2, shapes: [rect(0, 0, 40, 40)] }, { kind: "recess", value: 5, shapes: [rect(10, 10, 30, 30)] }]);
  solid("nothing high", [{ kind: "body", value: 0, shapes: [rect(0, 0, 40, 40)] }, { kind: "skip" as any, value: 3, shapes: [rect(0, 0, 4, 4)] }]);
  solid("points on a line and a spike", [{ kind: "body", value: 2, shapes: [poly([[0, 0], [10, 0], [20, 0], [30, 0], [30, 20], [15, 20], [15, 30], [15, 20], [0, 20]])] }]);
  solid("ring of holes touching", [{ kind: "body", value: 2, shapes: [rect(0, 0, 50, 50), rect(10, 10, 20, 20), rect(20, 10, 30, 20), rect(10, 20, 20, 30)] }]);
  body("plate", [{ op: "join", z0: 0, z1: 6, region: mrect(0, 0, 60, 40) }]);
  body("pocket and chamfer", [{ op: "join", z0: 0, z1: 10, region: mrect(0, 0, 60, 40), edge: { kind: "chamfer", size: 1.5 } }, { op: "cut", z0: 6, z1: 10, region: mrect(20, 10, 40, 30) }]);
  body("nothing", []);

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
