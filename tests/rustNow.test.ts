// Rust as WebAssembly in the window (src-wasm, the same files as src-tauri/src; loaded by src/wasm/rustNow.ts): the
// instant answers must be the same as the window's own calculation. Built by `npm run build:wasm` (npm run dev/build do it);
// without the built file the test is skipped.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { loadRustNow, rustNow, rustNowReady } from "../src/wasm/rustNow.ts";
import { allIntersections, perpFeet, primXY, quadrants, tangentPts, type Prim } from "../src/editor/snapGeom.ts";

const file = new URL("../public/wasm/cnc_core.wasm", import.meta.url);

test("Rust in WebAssembly: snap points like snapGeom.ts", { skip: !existsSync(file) && "public/wasm/cnc_core.wasm not built" }, async () => {
  assert.ok(await loadRustNow(readFileSync(file)), "loaded");
  assert.ok(rustNowReady());
  let seed = 7;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648) * 200 - 100;
  for (let k = 0; k < 40; k++) {
    const prims: Prim[] = [];
    for (let i = 0; i < 6; i++) {
      if (i % 3 === 2) prims.push({ k: "circ", c: { x: rnd(), y: rnd() }, r: Math.abs(rnd()) / 2 + 1, id: "c" + i, ...(k % 3 ? { a0: rnd() / 30, sweep: rnd() / 20 } : {}) });
      else prims.push({ k: "seg", a: { x: rnd(), y: rnd() }, b: { x: rnd(), y: rnd() }, id: "s" + i, i });
    }
    const from = k % 2 ? { x: rnd(), y: rnd() } : undefined;
    const r = rustNow<any>("snap_check", { job: { kind: "snap", prims: prims.map(primXY), ...(from ? { from } : {}) } });
    assert.ok(r, "answer " + k);
    const xy = (ps: { x: number; y: number }[]) => ps.map(q => ({ x: q.x, y: q.y }));
    assert.deepEqual(r.quads, xy(prims.flatMap(p => p.k === "circ" && (p as any).sweep !== undefined ? quadrants(p) : [])), "quads " + k);
    assert.deepEqual(r.ints, xy(allIntersections(prims)), "ints " + k);
    assert.deepEqual(r.perp, xy(from ? perpFeet(prims, from) : []), "perp " + k);
    assert.deepEqual(r.tan, xy(from ? tangentPts(prims, from) : []), "tan " + k);
  }
  // unknown command or broken job: null (the window calculates), and the module keeps working
  assert.equal(rustNow("no_such_command", {}), null);
  assert.equal(rustNow("snap_check", { job: { kind: "snap", prims: "x" } }), null);
  assert.ok(rustNow("snap_check", { job: { kind: "snap", prims: [] } }));
});
