// Tool dialog: the outline of a cutter (tip, flutes, neck, shank) now comes from Rust (src-wasm/toolprofile.rs via
// WebAssembly). It must give the same points, number for number, as the former TypeScript calculation
// (pinned in fixtures/toolprofile-pinned.json.gz) for every tool type, odd angles, missing values (pitch/neck/angle 0 or not set) and a tool whose
// shank is wider or narrower than the cutter.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { profileRust, type ToolGeom, type ToolType } from "../src/toolGraphics.ts";
import { pinned } from "./pinned.ts";

const TYPES: ToolType[] = ["endmill", "ball", "bullnose", "vbit", "chamfer", "countersink", "drill", "spotdrill", "reamer", "facemill", "threadmill", "taper"];

test("tool outline from Rust equals the window's", () => {
  const base: ToolGeom = { type: "endmill", diameter: 6, shankDia: 6, fluteLen: 15, length: 50, flutes: 2, helix: "up", angle: 90, tipDia: 0.2, cornerR: 1 };
  const vary: Partial<ToolGeom>[] = [
    {},
    { diameter: 3.175, shankDia: 6, fluteLen: 12.7, length: 38, angle: 60, tipDia: 0 },
    { diameter: 12, shankDia: 8, fluteLen: 0.05, length: 10, angle: 118, tipDia: 1.5, cornerR: 9 },
    { diameter: 0.8, shankDia: 3.175, fluteLen: 2.4, length: 38, angle: 7.3, tipDia: 0.25, cornerR: -1 },
    { diameter: 25.4, shankDia: 12.7, fluteLen: 40, length: 0, angle: 179.5, tipDia: 30, cornerR: 0.333 },
    { pitch: 1, angle: 60 },
    { pitch: 0, angle: 0 },
    { pitch: 0.1, angle: 55, fluteLen: 300 },
    { threadSingle: true, angle: 60, neckDia: 4.2 },
    { threadSingle: true, angle: 0, neckDia: 0, fluteLen: 1 },
    { threadSingle: true, diameter: 10, shankDia: 10, fluteLen: 30, neckDia: 9.9 },
  ];
  const gs = TYPES.flatMap(type => vary.map(v => ({ ...base, ...v, type }) as ToolGeom));
  const wants = pinned<unknown[]>("toolprofile");
  let n = 0;
  for (const type of TYPES) for (const v of vary) {
    const g: ToolGeom = { ...base, ...v, type };
    const ts = wants[n];
    const rs = profileRust(g);
    assert.ok(rs, `Rust answered for ${type}`);
    assert.deepEqual(rs, ts, `${type} ${JSON.stringify(v)}`);
    n++;
  }
  assert.equal(n, TYPES.length * vary.length);
});

test("tool outline: values JSON can't carry get no answer", () => {
  const g: ToolGeom = { type: "vbit", diameter: NaN, shankDia: 6, fluteLen: 15, length: 50, flutes: 2, helix: "up", angle: 90, tipDia: 0.2, cornerR: 0 };
  assert.equal(profileRust(g), null);
  assert.equal(profileRust({ ...g, diameter: 6, length: Infinity }), null);
});
