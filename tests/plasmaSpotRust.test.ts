// Plasma "cut, spot or skip": the answers of the former TypeScript (resolveOp + boxOf in src/plasmaSpot.ts) are pinned in
// tests/fixtures/plasmaspot-cases.json.gz; `cargo test same_plasma_spot` runs the same calls in Rust (plasmagcode.rs), and
// this test asks Rust (WebAssembly) for every call too.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/plasmaSpotRust.test.ts
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { rustNow } from "../src/wasm/rustNow.ts";
import * as S from "../src/plasmaSpot.ts";

const file = new URL("./fixtures/plasmaspot-cases.json.gz", import.meta.url);
const ring = (cx: number, cy: number, r: number, n = 24) => Array.from({ length: n }, (_, i) => ({ x: cx + r * Math.cos(i * 2 * Math.PI / n), y: cy + r * Math.sin(i * 2 * Math.PI / n) }));

function cases(): [unknown[], unknown][] {
  const s = S as any, out: [unknown[], unknown][] = [];
  const add = (shape: any, paths: any[], spotMax: number) => {
    const op = s.resolveOp(shape, paths, spotMax);
    const b = op === "spot" ? s.boxOf(paths) : null;
    out.push([JSON.parse(JSON.stringify(["shapeOp", shape, paths, spotMax])), op === "spot" ? { op, at: b.centre } : { op }]);
  };
  const holes = [ring(50, 50, 3), ring(10, -5, 0.5, 8), ring(0, 0, 3.0000000001), ring(100, 100, 10, 60), [{ x: 0, y: 0 }, { x: 6, y: 0 }, { x: 6, y: 2 }]];
  const pathSets = [...holes.flatMap(h => [[{ pts: h, closed: true }], [{ pts: h, closed: false }]]), [], [{ pts: holes[0], closed: true }, { pts: holes[1], closed: true }],
    [{ pts: [{ x: NaN, y: 1 }, { x: 2, y: Infinity }], closed: true }], [{ pts: [{ x: 1, y: 1 }], closed: true }], [{ pts: [{ x: 1, y: 1 }, { x: 1, y: 1 }], closed: true }]];
  const shapes = [{}, null, { millingMode: "inside" }, { millingMode: "outside" }, { millingMode: "on-line" }, { millingMode: "inside", plasmaOp: "cut" }, { millingMode: "inside", plasmaOp: "spot" },
    { millingMode: "outside", plasmaOp: "spot" }, { plasmaOp: "skip" }, { millingMode: "inside", plasmaOp: "auto" }, { millingMode: "inside", plasmaOp: "SPOT" }, { millingMode: "inside", plasmaOp: 1 },
    { plasmaOp: "spot" }, { millingMode: "INSIDE" }];
  for (const sh of shapes) for (const ps of pathSets) for (const m of [0, 6, 5.9, 6.0000000005, 20, -1, 1e-12]) add(sh, ps, m);
  return out;
}

test("plasma spot: pinned answers, and Rust gives the same", () => {
  const live = typeof (S as any).resolveOp === "function";
  if (live) {
    const out = JSON.stringify(cases()) + "\n";
    if (process.env.UPDATE_FIXTURES || !existsSync(file)) writeFileSync(file, gzipSync(out, { level: 9 }));
    assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – UPDATE_FIXTURES=1 after a wanted change");
  }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][];
  assert.ok(pinned.length > 500, "cases: " + pinned.length);
  const r = rustNow<unknown[]>("plasma_spot_check", { calls: pinned.map(c => c[0]) });
  if (r === null && live) return; // Rust's twin not built yet
  assert.ok(Array.isArray(r) && r.length === pinned.length, "no answer from Rust");
  const bad = pinned.flatMap(([c, want], i) => JSON.stringify(r![i]) === JSON.stringify(want) ? [] : [`${JSON.stringify(c).slice(0, 160)} → ${JSON.stringify(r![i])} want ${JSON.stringify(want)}`]);
  assert.deepEqual(bad.slice(0, 8), [], `${bad.length} differ`);
});
