// Checks after a generator: the answers of the former TypeScript (src/genCheck.ts) are pinned in
// tests/fixtures/gencheck-cases.json.gz; `cargo test same_gen_result` runs the same calls in Rust (genresult.rs), and this
// test asks Rust (WebAssembly) for every call too. cleanPoints answers with the numbers of the points that stay.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/genCheckRust.test.ts
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { rustNow } from "../src/wasm/rustNow.ts";
import * as G from "../src/genCheck.ts";

const file = new URL("./fixtures/gencheck-cases.json.gz", import.meta.url);
function rnd(seed: number) { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; }

function cases(): [unknown[], unknown][] {
  const g = G as any, out: [unknown[], unknown][] = [];
  const add = (call: unknown[], f: () => unknown) => out.push([JSON.parse(JSON.stringify(call)), JSON.parse(JSON.stringify(f() ?? null))]);
  const r = rnd(5);
  const pts = (n: number, s = 50) => Array.from({ length: n }, () => ({ x: r() * s, y: r() * s }));
  // clean points: near doubles, at the joint, too few left
  for (let k = 0; k < 60; k++) {
    const n = 1 + Math.floor(r() * 12), p = pts(n, 3);
    if (r() < 0.5 && p.length > 1) p.splice(1, 0, { x: p[0].x + (r() - 0.5) * 0.02, y: p[0].y });
    if (r() < 0.3) p.push({ x: p[0].x + 0.003, y: p[0].y - 0.002 });
    for (const closed of [false, true]) for (const tol of [0.01, 0.5, 2]) {
      add(["cleanPoints", p, closed, tol], () => { const keep = g.cleanPoints(p, closed, tol); return keep.map((q: any) => p.indexOf(q)); });
    }
  }
  // thinnest web: rings and lines at various distances
  const ring = (cx: number, cy: number, rr: number, n = 24) => Array.from({ length: n }, (_, i) => ({ x: cx + rr * Math.cos(2 * Math.PI * i / n), y: cy + rr * Math.sin(2 * Math.PI * i / n) }));
  for (let k = 0; k < 50; k++) {
    const paths = Array.from({ length: 1 + Math.floor(r() * 5) }, () => r() < 0.6 ? { pts: ring(r() * 60, r() * 60, 1 + r() * 15, 8 + Math.floor(r() * 30)), closed: true } : { pts: pts(2 + Math.floor(r() * 6), 60), closed: false });
    for (const limit of [0.8, 1.5, 3, 0.1, 10]) add(["thinnestWeb", paths, limit], () => g.thinnestWeb(paths, limit));
  }
  add(["thinnestWeb", [], 1], () => g.thinnestWeb([], 1));
  add(["thinnestWeb", [{ pts: [{ x: 0, y: 0 }, { x: 10, y: 0 }], closed: false }, { pts: [{ x: 0, y: 0.7 }, { x: 10, y: 0.7 }], closed: false }], 0.8], () => g.thinnestWeb([{ pts: [{ x: 0, y: 0 }, { x: 10, y: 0 }], closed: false }, { pts: [{ x: 0, y: 0.7 }, { x: 10, y: 0.7 }], closed: false }], 0.8));
  add(["thinnestWeb", [{ pts: [{ x: -5, y: -5 }, { x: -5, y: -5 }], closed: true }, { pts: [{ x: -5, y: -5.2 }], closed: false }], 1], () => g.thinnestWeb([{ pts: [{ x: -5, y: -5 }, { x: -5, y: -5 }], closed: true }, { pts: [{ x: -5, y: -5.2 }], closed: false }], 1));
  // outside the bed
  for (let k = 0; k < 40; k++) {
    const paths = Array.from({ length: 1 + Math.floor(r() * 3) }, () => ({ pts: pts(1 + Math.floor(r() * 5), 120).map(q => ({ x: q.x - 10, y: q.y - 10 })), closed: r() < 0.5 }));
    for (const [w, h] of [[100, 100], [300, 200], [50, 120]]) for (const tol of [0.01, 5]) add(["outsideBed", paths, w, h, tol], () => g.outsideBed(paths, w, h, tol));
  }
  add(["outsideBed", [], 100, 100, 0.01], () => g.outsideBed([], 100, 100, 0.01));
  add(["outsideBed", [{ pts: [], closed: true }], 100, 100, 0.01], () => g.outsideBed([{ pts: [], closed: true }], 100, 100, 0.01));
  add(["outsideBed", [{ pts: [{ x: -0.01, y: 100.01 }], closed: false }], 100, 100, 0.01], () => g.outsideBed([{ pts: [{ x: -0.01, y: 100.01 }], closed: false }], 100, 100, 0.01));
  for (const m of ["plasma", "mill", "laser", "lathe", "", "plotter"]) add(["minWebFor", m], () => g.minWebFor(m));
  return out;
}

test("generator checks: pinned answers, and Rust gives the same", () => {
  const live = typeof (G as any).thinnestWeb === "function" && !String((G as any).thinnestWeb).includes("genNow");
  if (live) {
    const text = JSON.stringify(cases()) + "\n";
    if (process.env.UPDATE_FIXTURES || !existsSync(file)) writeFileSync(file, gzipSync(text, { level: 9 }));
    assert.equal(gunzipSync(readFileSync(file)).toString(), text, "fixture differs – UPDATE_FIXTURES=1 after a wanted change");
  }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][];
  assert.ok(pinned.length > 500, "cases: " + pinned.length);
  const r = rustNow<unknown[]>("gen_result_check", { calls: pinned.map(c => c[0]) });
  if (r === null && live) return; // Rust's twin not built yet
  assert.ok(Array.isArray(r) && r.length === pinned.length, "no answer from Rust");
  const bad = pinned.flatMap(([c, want], i) => JSON.stringify(r![i]) === JSON.stringify(want) ? [] : [`${JSON.stringify(c).slice(0, 140)} → ${JSON.stringify(r![i])} want ${JSON.stringify(want)}`]);
  assert.deepEqual(bad.slice(0, 8), [], `${bad.length} differ`);
});
