// Bézier curves and distributing: TypeScript (src/editor/bezierCore.ts, distribute.ts) and Rust (src-tauri/src/editmath.rs)
// must give the same result. This test pins the TypeScript answers in tests/fixtures/editmath-cases.json.gz;
// `cargo test same_edit_math` runs the same jobs in Rust and compares them.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/editMathRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { flatten, type BezNode } from "../src/editor/bezierCore.ts";
import { distributeDeltas, type Extent } from "../src/editor/distribute.ts";
import { nodesForRust, plateSummary, pointsSummary, printCutSummary } from "../src/editor/editMathRust.ts";
import { MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/editmath-cases.json.gz", import.meta.url);
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v));
const N = (x: number, y: number, hi?: [number, number], ho?: [number, number], smooth = false): BezNode =>
  ({ x: x * PX, y: y * PX, ...(hi ? { hi: { x: hi[0] * PX, y: hi[1] * PX } } : {}), ...(ho ? { ho: { x: ho[0] * PX, y: ho[1] * PX } } : {}), ...(smooth ? { smooth } : {}) });

test("bezier and distribute: pinned result for Rust (editmath-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  const fl = (name: string, nodes: BezNode[], closed: boolean) => add("flatten: " + name, { op: "flatten", nodes: nodesForRust(nodes), closed }, pointsSummary(flatten(nodes, closed)));
  fl("straight corners, open", [N(0, 0), N(40, 0), N(40, 20)], false);
  fl("straight corners, closed", [N(0, 0), N(40, 0), N(40, 20), N(0, 20)], true);
  fl("one round node", [N(0, 0, undefined, [10, 0]), N(30, 20, [30, 10])], false);
  const k = 0.5523 * 25;
  fl("circle from four nodes", [N(25, 0, [25, -k], [25, k], true), N(0, 25, [k, 25], [-k, 25], true), N(-25, 0, [-25, k], [-25, -k], true), N(0, -25, [-k, -25], [k, -25], true)], true);
  fl("mixed corners and curves", [N(0, 0), N(20, 0, undefined, [30, 0]), N(40, 20, [40, 10]), N(20, 40), N(0, 30, [10, 40], [-10, 20])], true);
  fl("tiny curve (fewest steps)", [N(0, 0, undefined, [0.01, 0.01]), N(0.02, 0, [0.015, 0.01])], false);
  fl("huge curve (most steps)", [N(0, 0, undefined, [0, 3000]), N(4000, 0, [4000, 3000])], false);
  fl("handle on the node", [N(0, 0, undefined, [0, 0]), N(10, 10)], false);
  fl("single node", [N(5, 5)], false);
  fl("single node closed", [N(5, 5, [6, 6], [4, 4])], true);
  fl("two nodes closed", [N(0, 0, [0, -5], [0, 5]), N(10, 0, [10, 5], [10, -5])], true);

  const di = (name: string, items: Extent[]) => add("distribute: " + name, { op: "distribute", items }, distributeDeltas(items));
  di("three of different width", [{ min: 0, max: 10 }, { min: 12, max: 40 }, { min: 90, max: 100 }]);
  di("unsorted", [{ min: 90, max: 100 }, { min: 0, max: 10 }, { min: 30, max: 35 }, { min: 50, max: 70 }]);
  di("same start, different end", [{ min: 0, max: 30 }, { min: 0, max: 10 }, { min: 40, max: 45 }, { min: 70, max: 75 }]);
  di("a long one reaches furthest", [{ min: 0, max: 10 }, { min: 5, max: 200 }, { min: 50, max: 60 }, { min: 120, max: 130 }]);
  di("overlapping (negative gap)", [{ min: 0, max: 50 }, { min: 10, max: 60 }, { min: 20, max: 70 }]);
  di("all the same", [{ min: 5, max: 10 }, { min: 5, max: 10 }, { min: 5, max: 10 }]);
  di("only two", [{ min: 0, max: 1 }, { min: 5, max: 6 }]);
  di("odd numbers", [{ min: 3.3, max: 7.71 }, { min: 19.07, max: 22.2 }, { min: -4.4, max: -1.9 }, { min: 33.33, max: 44.44 }, { min: 10.1, max: 10.2 }]);

  type XY = { x: number; y: number };
  const Q = (x: number, y: number): XY => ({ x: x * PX, y: y * PX });
  const probe = [Q(0, 0), Q(100, 50), Q(-20, 300)];
  const pc = (name: string, a: [XY, XY], b1: XY, b2: XY) => add("printCut: " + name, { op: "printCut", marks: a, b1, b2, unitsPerMm: PX, probe }, printCutSummary(a, b1, b2, PX, probe));
  pc("straight", [Q(20, 20), Q(180, 20)], Q(25, 22), Q(185, 22));
  pc("turned a bit", [Q(20, 20), Q(180, 120)], Q(24, 18), Q(181.5, 124.2));
  pc("marks picked right to left", [Q(180, 20), Q(20, 20)], Q(25, 22), Q(185, 22));
  pc("same column, top first", [Q(50, 150), Q(50, 10)], Q(52, 9), Q(51, 149));
  pc("turned past 180°", [Q(20, 20), Q(180, 20)], Q(185, 22), Q(25, 21));
  pc("length off", [Q(20, 20), Q(180, 20)], Q(25, 22), Q(195, 22));
  pc("marks too close", [Q(20, 20), Q(25, 20)], Q(25, 22), Q(30, 22));
  const pl = (name: string, c: XY, e: XY) => add("plate: " + name, { op: "plate", c, e, unitsPerMm: PX, probe }, plateSummary(c, e, PX, probe));
  pl("straight plate", Q(5, 5), Q(300, 5));
  pl("plate turned 3°", Q(12.5, 7.25), Q(12.5 + 250 * Math.cos(0.05), 7.25 + 250 * Math.sin(0.05)));
  pl("plate turned too much", Q(0, 0), Q(100, 50));
  pl("points too close", Q(0, 0), Q(4, 0.1));
  pl("edge to the left", Q(200, 10), Q(20, 12));

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
