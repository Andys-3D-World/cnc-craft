// Facing (Planfräsen): the toolpath now comes from Rust (src-wasm/facing.rs, command facing_path). It must give the
// same lines, passes, rows and length as the former TypeScript calculation (pinned in fixtures/facing-pinned.json.gz): rows along X and Y, odd
// sizes and step-overs, depths that are not a multiple of the step, bed bounds that cut the run-out, a strip only
// one row high, and nonsense values (empty).
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { facingPath, facingJsonOk, type FacingParams } from "../src/facing.ts";
import { rustNow } from "../src/wasm/rustNow.ts";
import { pinned } from "./pinned.ts";

const base: FacingParams = { x0: 0, y0: 0, w: 100, h: 50, depth: 1, stepZ: 0.5, toolD: 20, stepOver: 0.5, feed: 1000, plunge: 200, safeZ: 5, dir: "x" };

test("facing path from Rust equals the window's", () => {
  const vary: Partial<FacingParams>[] = [
    {}, { dir: "y" }, { x0: 12.3456, y0: -7.77, w: 333.3, h: 123.45, depth: 0.7, stepZ: 0.3, toolD: 31.75, stepOver: 0.66, feed: 1234.5, plunge: 99.5 },
    { stepOver: 0.01 }, { stepOver: 2 }, { h: 0.5 }, { w: 1e-3, h: 1e-3 }, { depth: 3, stepZ: 1 }, { depth: 0.1, stepZ: 5 },
    { bounds: { x0: 0, y0: 0, x1: 100, y1: 50 } }, { dir: "y", bounds: { x0: -5, y0: 3, x1: 90, y1: 47.5 } },
    { bounds: { x0: 0, y0: 60, x1: 100, y1: 80 } }, { depth: 0 }, { w: -1 }, { toolD: 0 }, { stepZ: -1 }, { safeZ: 12.3456789 },
  ];
  const wants = pinned("facing");
  let n = 0;
  for (const [i, v] of vary.entries()) {
    const p = { ...base, ...v };
    assert.ok(facingJsonOk(p));
    const r = rustNow("facing_path", { p });
    assert.ok(r, "Rust answered");
    assert.deepEqual(r, wants[i], JSON.stringify(v));
    assert.deepEqual(facingPath(p), wants[i]);
    n++;
  }
  assert.equal(n, 17);
});

test("facing: values JSON can't carry give no path", () => {
  assert.equal(facingJsonOk({ ...base, w: NaN }), false);
  assert.equal(facingJsonOk({ ...base, bounds: { x0: 0, y0: 0, x1: Infinity, y1: 5 } }), false);
  const empty = { lines: [], passes: 0, rows: 0, length: 0 };
  assert.deepEqual(facingPath({ ...base, w: NaN }), empty);
  assert.deepEqual(facingPath({ ...base, feed: NaN }), empty);
});
