// Wood joints: TypeScript (src/joints.ts) and Rust (src-tauri/src/joints.rs) must give the same two parts, the same
// number of segments and bones and the same warnings – box joints with dogbones, T-bones or nothing, for the mill and
// the laser, with and without clearance; dovetails in the plane at several angles and depths, with rounded corners.
// Pinned in fixtures/joint-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test joints
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { type JointOptions, type XY } from "../src/joints.ts"; // offsetArea: only Rust now (offset_area as WebAssembly)
import { addBones, offsetArea } from "./camParts.ts"; // only in Rust now; the fixture was recorded when TypeScript did it too
import { joint, near } from "./rustGen.ts";
import type { MultiPolygon } from "polygon-clipping";
import { concaveCorners } from "./geomCheck.ts";
 // the tests' own reference (the program: only Rust)

const file = new URL("./fixtures/joint-cases.json.gz", import.meta.url);
const base: JointOptions = { kind: "finger", width: 100, thickness: 12, count: 5, lengthA: 80, lengthB: 80, tool: 6, clearance: 0.1,
  relief: "dogbone", angle: 10, depth: 15 };

test("wood joints: pinned result for Rust (joint-cases.json.gz)", () => {
  const cases: { name: string; what?: string; o?: JointOptions; job?: unknown; want: unknown }[] = [];
  const add = (name: string, more: Partial<JointOptions>) => {
    const o = { ...base, ...more };
    let want: unknown;
    want = JSON.parse(JSON.stringify(joint(o)));
    cases.push({ name, o, want });
  };
  for (const relief of ["dogbone", "tbone", "none"] as const) for (const tool of [0, 3, 6]) add(`finger ${relief} tool ${tool}`, { relief, tool });
  add("finger even count", { count: 6 });
  add("finger two", { count: 2, relief: "tbone" });
  add("finger many", { count: 21, width: 300, thickness: 6, tool: 3.175 });
  add("finger no clearance", { clearance: 0 });
  add("finger big clearance", { clearance: 0.6, tool: 4 });
  add("finger tool too big", { count: 11, width: 50, tool: 8 });
  add("finger short parts", { lengthA: 5, lengthB: 5 });
  add("finger thin", { thickness: 3, width: 40, count: 7, tool: 2 });
  add("finger odd sizes", { width: 87.3, thickness: 11.7, count: 7, tool: 5.2, clearance: 0.15 });
  for (const angle of [3, 10, 20, 30]) add(`dovetail ${angle}°`, { kind: "dovetail", angle });
  for (const tool of [0, 3, 6]) add(`dovetail tool ${tool}`, { kind: "dovetail", tool, count: 3 });
  add("dovetail one", { kind: "dovetail", count: 1, depth: 30 });
  add("dovetail narrow", { kind: "dovetail", count: 12, width: 100, depth: 20, angle: 25 });
  add("dovetail shallow", { kind: "dovetail", depth: 2, tool: 2 });
  add("dovetail no clearance", { kind: "dovetail", clearance: 0, tool: 0 });
  add("dovetail big clearance", { kind: "dovetail", clearance: 1, tool: 8, count: 4 });
  add("dovetail short B", { kind: "dovetail", lengthB: 5, lengthA: 10 });
  add("dovetail wide", { kind: "dovetail", width: 600, count: 9, depth: 40, tool: 6.35 });
  add("finger tool just fits", { tool: 19.8, clearance: 0.5 });
  // the helpers by themselves: areas with holes, corners of holes, flat and sharp corners
  const run = (f: () => unknown) => { try { return JSON.parse(JSON.stringify(f())); } catch (e) { return { err: e instanceof TypeError ? "TypeError" : String((e as Error).message) }; } };
  const sq = (x0: number, y0: number, x1: number, y1: number, cw = false): XY[] => { const r: XY[] = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]; return cw ? r.reverse() : r; };
  const star = (n: number, r0: number, r1: number): XY[] => { const r: XY[] = Array.from({ length: 2 * n }, (_, i) => { const a = Math.PI * i / n, d = i % 2 ? r0 : r1; return [d * Math.cos(a), d * Math.sin(a)] as XY; }); return [...r, r[0]]; };
  const lShape: XY[] = [[0, 0], [60, 0], [60, 20], [20, 20], [20, 60], [0, 60], [0, 0]];
  const framed: MultiPolygon = [[sq(0, 0, 100, 80), sq(20, 20, 80, 60, true)], [lShape.map(([x, y]) => [x + 120, y] as XY)]];
  const flat: XY[] = [[0, 0], [50, 0], [50, 10], [40, 10.5], [30, 12], [25, 30], [0, 30], [0, 0]];
  const notch40: XY[] = [[0, 0], [40, 0], [40, 30], [20, 30 - 20 * Math.tan(Math.PI / 9)], [0, 30], [0, 0]];
  const vNotch: XY[] = [[0, 0], [20, 0], [20, 20], [12, 20], [10, 5], [8, 20], [0, 20], [0, 0]];
  for (const kind of ["dogbone", "tbone"] as const) for (const [nm, rg] of [["notch40", notch40], ["vNotch", vNotch]] as [string, XY[]][])
    cases.push({ name: `bones ${kind} ${nm}`, what: "bones", job: { m: [[rg]], r: 1.5, kind }, want: run(() => addBones([[rg]], 1.5, kind)) });
  for (const minTurn of [30, 80]) cases.push({ name: `corners vNotch ${minTurn}°`, what: "corners", job: { ring: vNotch, hole: false, minTurn }, want: run(() => concaveCorners(vNotch, false, minTurn)) });
  for (const d of [3, -2, 0.05, -0.05]) cases.push({ name: `offset frame ${d}`, what: "offset", job: { m: framed, d }, want: run(() => offsetArea(framed, d)) });
  cases.push({ name: "offset star", what: "offset", job: { m: [[star(7, 10, 25)]], d: -1.5 }, want: run(() => offsetArea([[star(7, 10, 25)]], -1.5)) });
  for (const kind of ["dogbone", "tbone"] as const) for (const m of [framed, [[flat]] as MultiPolygon, [[star(5, 8, 20)]] as MultiPolygon])
    cases.push({ name: `bones ${kind} ${m.length}/${m[0][0].length}`, what: "bones", job: { m, r: 2, kind }, want: run(() => addBones(m, 2, kind)) });
  for (const [ring, hole] of [[lShape, false], [sq(20, 20, 80, 60, true), true], [sq(20, 20, 80, 60), true], [flat, false], [star(6, 9, 20), false]] as [XY[], boolean][])
    for (const minTurn of [0, 10, 30, 80]) cases.push({ name: `corners ${ring.length} hole ${hole} ${minTurn}°`, what: "corners", job: { ring, hole, minTurn }, want: run(() => concaveCorners(ring, hole, minTurn)) });
  assert.ok(cases.length >= 30 && cases.some(c => (c.want as { warnings?: string[] }).warnings?.length));
  // only Rust makes the joint now: its answers come in its own field order – the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(JSON.stringify(cases) + "\n", { level: 9 })); return; }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as typeof cases;
  assert.equal(cases.length, pinned.length);
  cases.forEach((c, i) => near(c.want, pinned[i].want, c.name));
});
