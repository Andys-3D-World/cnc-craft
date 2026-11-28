// Wood joints: TypeScript (src/joints.ts) and Rust (src-tauri/src/joints.rs) must give the same two parts, the same
// number of segments and bones and the same warnings – box joints with dogbones, T-bones or nothing, for the mill and
// the laser, with and without clearance; dovetails in the plane at several angles and depths, with rounded corners.
// Pinned in fixtures/joint-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test joints
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { joint, type JointOptions } from "../src/joints.ts";

const file = new URL("./fixtures/joint-cases.json.gz", import.meta.url);
const base: JointOptions = { kind: "finger", width: 100, thickness: 12, count: 5, lengthA: 80, lengthB: 80, tool: 6, clearance: 0.1,
  relief: "dogbone", angle: 10, depth: 15 };

test("wood joints: pinned result for Rust (joint-cases.json.gz)", () => {
  const cases: { name: string; o: JointOptions; want: unknown }[] = [];
  const add = (name: string, more: Partial<JointOptions>) => {
    const o = { ...base, ...more };
    let want: unknown;
    try { want = JSON.parse(JSON.stringify(joint(o))); } catch (e) { want = { err: e instanceof TypeError ? "TypeError" : String((e as Error).message) }; }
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
  assert.ok(cases.length >= 30 && cases.some(c => (c.want as { warnings?: string[] }).warnings?.length));
  const text = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(text, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), text, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
