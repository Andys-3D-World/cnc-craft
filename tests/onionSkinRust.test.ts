// Onion skin rules: the answers of the former TypeScript (src/onionSkin.ts) are pinned in
// tests/fixtures/skin-cases.json.gz; `cargo test same_skin` runs the same calls in Rust (onionskin.rs), and this test
// asks Rust (WebAssembly) for every call too.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/onionSkinRust.test.ts
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { rustNow } from "../src/wasm/rustNow.ts";
import * as O from "../src/onionSkin.ts";

const file = new URL("./fixtures/skin-cases.json.gz", import.meta.url);
const json = (v: unknown) => JSON.parse(JSON.stringify(v === undefined ? null : v));

/** every call the way onionskin.rs names it, with its answer from the window's code (while it still exists) */
function cases(): [unknown[], unknown][] {
  const out: [unknown[], unknown][] = [];
  const o = O as any;
  const add = (call: unknown[], f: () => unknown) => out.push([json(call), json(f())]);

  const sq = [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 10 }];
  const types = [
    { type: "circle", x: 5, y: 5, r: 3 },
    { type: "polyline", closed: true, points: sq },
    { type: "polyline", closed: true, points: sq.slice(0, 2) },
    { type: "polyline", closed: false, points: sq },
    { type: "polyline", closed: "yes", points: sq },
    { type: "polyline", closed: true, points: "x" },
    { type: "polyline", closed: true },
    { type: "rect", x: 0, y: 0, w: 5, h: 5 },
    { type: "line" },
    { type: "arc" },
    { type: "text" },
    {},
  ];
  const modes = [undefined, null, "", 0, false, "outside", "inside", "pocket", "drill", "on-line", "vcarve", "face"];
  const skins = [{}, { skinH: 0.3 }, { skinH: "0.5", skinCut: true, skinFeed: "250" }, { skinH: 99 }, { skinH: 0.001 }, { skinH: 0 }, { skinH: -1 },
    { skinH: "abc" }, { skinH: null }, { skinH: "" }, { skinH: "  " }, { skinH: " 0.4 " }, { skinH: "0x1" }, { skinH: "1e-1" }, { skinH: "Infinity" },
    { skinH: "1,5" }, { skinH: true }, { skinH: [1] }, { skinH: 1e308 }, { skinH: 0.3, skinCut: "yes" }, { skinH: 0.3, skinCut: 1 },
    { skinH: 0.3, skinFeed: 1 }, { skinH: 0.3, skinFeed: -5 }, { skinH: 0.3, skinFeed: "" }, { skinH: 0.3, skinFeed: "  " }, { skinH: 0.3, skinFeed: "12abc" },
    { skinH: 2.5, skinCut: true, skinFeed: 9.5 }, { skinH: 3, skinCut: true, skinFeed: 1e6 }, { skinH: "+.5" }, { skinH: "-0.5" }, { skinH: ".5e1" }, { skinH: "5." }];

  // settings and fits of single shapes
  for (const t of types) for (const m of modes) add(["fits", { ...t, millingMode: m }], () => o.skinFits({ ...t, millingMode: m }));
  for (const t of types) for (const ops of [undefined, [], [{ kind: "pocket" }], [{ kind: "outside", depth: -3 }], [null, { kind: "inside" }], "x", [{}]])
    add(["fits", { ...t, millingMode: "pocket", ops }], () => o.skinFits({ ...t, millingMode: "pocket", ops }));
  for (const s of skins) add(["settings", s], () => o.skinSettings(s));
  add(["settings", null], () => o.skinSettings(null));
  add(["settings", 5], () => o.skinSettings(5));

  // roles: the base shape, further operations (opOf), rest machining (restOf)
  const closed = { type: "polyline", closed: true, points: sq };
  for (const sk of [{}, { skinH: 0.3 }, { skinH: 0.5, skinCut: true }])
    for (const t of [closed, types[0], types[3], types[8]])
      for (const m of modes) for (const d of [undefined, null, -3, -6, "-6", "x", 2, -6.0000000001])
        add(["role", { ...t, ...sk, millingMode: m, millingDepth: d }], () => o.skinRole({ ...t, ...sk, millingMode: m, millingDepth: d }));
  const ops = [[{ kind: "outside", depth: -3 }], [{ kind: "inside", depth: -9 }], [{ kind: "inside" }], [{ kind: "inside", depth: null }],
    [{ kind: "outside", depth: "x" }], [{ kind: "pocket", depth: -20 }], [{ kind: "outside", depth: 2 }, { kind: "outside", depth: -6 }], []];
  for (const op of ops) for (const m of ["outside", "pocket", "inside"]) for (const d of [-3, -6, -9, "abc"]) {
    const base = { ...closed, skinH: 0.3, millingMode: m, millingDepth: d, ops: op };
    add(["role", base], () => o.skinRole(base));
    for (const cm of ["outside", "inside", "pocket"]) for (const cd of [-3, -6, -9, -1, null]) {
      const copy = { ...closed, skinH: 0.3, millingMode: cm, millingDepth: cd, opOf: base };
      add(["role", copy], () => o.skinRole(copy));
    }
  }
  for (const opOf of [null, false, 0, "", undefined]) {
    const s = { ...closed, skinH: 0.3, millingMode: "outside", millingDepth: -6, opOf };
    add(["role", s], () => o.skinRole(s));
  }
  for (const restOf of [true, 1, "a", {}, null, 0, "", false]) {
    const s = { ...closed, skinH: 0.3, millingMode: "outside", millingDepth: -6, restOf };
    add(["role", s], () => o.skinRole(s));
  }
  // opOf whose base has no skin / cannot fit
  add(["role", { ...closed, skinH: 0.3, millingMode: "outside", opOf: { ...closed, millingMode: "outside" } }], () => o.skinRole({ ...closed, skinH: 0.3, millingMode: "outside", opOf: { ...closed, millingMode: "outside" } }));
  add(["role", { ...closed, millingMode: "outside", opOf: { type: "line", skinH: 0.3 } }], () => o.skinRole({ ...closed, millingMode: "outside", opOf: { type: "line", skinH: 0.3 } }));
  add(["role", { type: "line", skinH: 0.3 }], () => o.skinRole({ type: "line", skinH: 0.3 }));
  add(["role", null], () => o.skinRole(null));

  // plans and feeds
  const sets = [{ h: 0.3, cut: false, feed: 0 }, { h: 0.3, cut: true, feed: 0 }, { h: 0.5, cut: true, feed: 250 }, { h: 3, cut: true, feed: 0 }, { h: 0.05, cut: false, feed: 0 }, { h: 2.5, cut: true, feed: 10 }];
  for (const s of sets) for (const depth of [-6, -12, -6.3, -0.3, -0.31, -0.35, 0, 2, -6.004, -6.006, -25])
    for (const step of [2, 2.5, 1, 0.04, -2, 0])
      for (const under of [null, 6, 4.7, 6.2, 0, -1, 12]) add(["plan", depth, step, s, under], () => o.skinPlan(depth, step, s, under === null ? undefined : under));
  for (const s of sets) for (const normal of [1000, 1200, 15, 5, 0.5, 333, 1]) add(["feed", s, normal], () => o.skinFeed(s, normal));
  for (const [t, st, from] of [[-6, 2, 0], [-6.3, 2, 0], [0, 2, 0], [2, 1, 0], [-6, 2, -5.7], [-6, 2, -6], [-1e-9, 1, 0], [-10, 3, -1]] as number[][])
    add(["passes", t, st, from], () => o.depthPasses(t, st, from));
  return out;
}

test("onion skin: pinned answers, and Rust gives the same", () => {
  const live = typeof (O as any).skinRole === "function";
  if (live) {
    const out = JSON.stringify(cases()) + "\n";
    if (process.env.UPDATE_FIXTURES || !existsSync(file)) writeFileSync(file, gzipSync(out, { level: 9 }));
    assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – UPDATE_FIXTURES=1 after a wanted change");
  }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][];
  assert.ok(pinned.length > 2000, "cases: " + pinned.length);
  const r = rustNow<unknown[]>("skin_check", { calls: pinned.map(c => c[0]) });
  if (r === null && live) return; // Rust's twin not built yet
  assert.ok(Array.isArray(r) && r.length === pinned.length, "no answer from Rust");
  const bad = pinned.flatMap(([c, want], i) => JSON.stringify(r![i]) === JSON.stringify(want) ? [] : [`${JSON.stringify(c).slice(0, 160)} → ${JSON.stringify(r![i])} want ${JSON.stringify(want)}`]);
  assert.deepEqual(bad.slice(0, 10), [], `${bad.length} differ`);
});

test("onion skin: the window sends slimmed shapes (no point lists) and still gets the pinned answers", () => {
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][];
  const want = new Map<string, Record<string, unknown>>();
  for (const [c, r] of pinned) if (["role", "fits", "settings"].includes(c[0] as string)) {
    const k = JSON.stringify(c[1]);
    want.set(k, { ...(want.get(k) ?? {}), [c[0] as string]: r });
  }
  const shapes = [...want.keys()].map(k => JSON.parse(k));
  // a long point list and points that are not numbers must not change anything
  const many = { type: "polyline", closed: true, points: Array.from({ length: 5000 }, (_, i) => ({ x: Math.cos(i), y: Math.sin(i) })), skinH: 0.3, millingDepth: -6 };
  const facts = O.skinFacts([...shapes, many, { ...many, opOf: many, millingMode: "inside" }])!;
  assert.ok(facts, "no answer from Rust");
  shapes.forEach((s, i) => {
    const w = want.get(JSON.stringify(s))!;
    for (const k of ["role", "fits", "settings"] as const) if (k in w) assert.deepEqual(facts[i][k], w[k], `${k} ${JSON.stringify(s).slice(0, 120)}`);
  });
  assert.deepEqual(facts.slice(-2).map(f => f.role), ["skin", "skin"]);
  // a further operation whose depth is not a number is left out (as before), not taken as "no depth" (−1)
  const base = { type: "circle", skinH: 0.3, millingMode: "pocket", ops: [{ kind: "outside", depth: NaN }, { kind: "outside", depth: -6 }] };
  const f = O.skinFacts([{ type: "circle", skinH: 0.3, millingMode: "outside", millingDepth: -6, opOf: base }, { type: "circle", skinH: 0.3, millingMode: "outside", millingDepth: -1, opOf: base }])!;
  assert.deepEqual(f.map(x => x.role), ["skin", "plain"]);
  assert.deepEqual(O.skinFacts([]), []);
});
