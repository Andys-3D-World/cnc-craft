// Birdhouses: only Rust (src-tauri/src/birdhouse.rs, here in the WebAssembly build) makes them now – the TypeScript copy is
// deleted and the pinned answers stay the reference. Rust must keep giving the same panels, finished size,
// problem and entrance height – nest boxes with finger joints, roof tabs, every eave decoration, cleaning door on pins,
// perch, drain, vents and hanging holes; ornaments with every base plate, ridge hanger, entrance shape and the frame; kerf;
// and every problem (too small, entrance too wide, too low).
// Pinned in fixtures/birdhouse-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test birdhouses
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { HANGERS, ENTRANCES, BASES, ROOF_EDGES, type BirdhouseOptions } from "../src/birdhouse.ts";
import { birdhouse } from "./rustGen.ts";

const file = new URL("./fixtures/birdhouse-cases.json.gz", import.meta.url);
const nest: BirdhouseOptions = { w: 120, d: 120, h: 180, t: 6, finger: 20, kerf: 0, pitch: 40, overhang: 25, hole: 32,
  perch: false, drain: true, vent: true, hang: true, door: false, kind: "nest", roofTabs: true, roofEdge: "plain", edgeCount: 0 };
const orn: BirdhouseOptions = { w: 40, d: 34, h: 32, t: 3, finger: 8, kerf: 0, pitch: 45, overhang: 4, hole: 14, perch: true,
  drain: false, vent: false, hang: false, door: false, kind: "ornament", hanger: "ring", entrance: "circle", frame: true, base: "rect", baseMargin: 5,
  roofTabs: true, roofEdge: "scallops", edgeCount: 0 };

test("birdhouses: pinned result for Rust (birdhouse-cases.json.gz)", () => {
  const cases: { name: string; o: BirdhouseOptions; want: unknown }[] = [];
  const add = (name: string, base: BirdhouseOptions, more: Partial<BirdhouseOptions>) => {
    const o = { ...base, ...more };
    let want: unknown;
    want = JSON.parse(JSON.stringify(birdhouse(o)));
    cases.push({ name, o: JSON.parse(JSON.stringify(o)), want });
  };
  add("nest", nest, {});
  for (const roofEdge of ROOF_EDGES) add(`nest eave ${roofEdge}`, nest, { roofEdge });
  add("nest eave count 5", nest, { roofEdge: "petals", edgeCount: 5 });
  add("nest door", nest, { door: true, perch: true });
  add("nest door kerf", nest, { door: true, kerf: 0.15, roofEdge: "waves" });
  add("nest no tabs", nest, { roofTabs: false, hang: false, vent: false, drain: false });
  add("nest small overhang", nest, { overhang: 3 });
  add("nest no overhang", nest, { overhang: 0, roofEdge: "teeth" });
  add("nest steep", nest, { pitch: 60, finger: 12 });
  add("nest flat", nest, { pitch: 10 });
  add("nest kerf", nest, { kerf: 0.2 });
  add("nest thin", nest, { t: 3, finger: 8, w: 90, d: 90, h: 140, hole: 28 });
  add("nest too small", nest, { w: 20 });
  add("nest hole too wide", nest, { hole: 120 });
  add("nest hole too low", nest, { h: 50, hole: 45 });
  add("nest thin door", nest, { t: 3, finger: 8, w: 90, d: 90, h: 140, hole: 28, door: true, roofEdge: "scallops" });
  add("nest thin scallops", nest, { t: 3, finger: 8, w: 90, d: 90, h: 140, hole: 28, roofEdge: "scallops" });
  add("nest just too low", nest, { h: 40 });
  add("nest hole just too wide", nest, { hole: 101.5 });
  add("nest overhang 10", nest, { overhang: 10 });
  add("nest low vents", nest, { h: 33 });
  add("nest odd numbers", nest, { w: 113.3, d: 97.7, h: 173.1, t: 5.5, finger: 17.7, overhang: 21.3, pitch: 37.5, hole: 34, kerf: 0.13 });
  for (const hanger of HANGERS) add(`ornament hanger ${hanger}`, orn, { hanger });
  for (const entrance of ENTRANCES) add(`ornament entrance ${entrance}`, orn, { entrance });
  for (const base of BASES) add(`ornament base ${base}`, orn, { base });
  add("ornament no frame", orn, { frame: false, perch: false });
  add("ornament plain eave", orn, { roofEdge: "plain", roofTabs: false });
  add("ornament kerf", orn, { kerf: 0.1, base: "wave", hanger: "crown" });
  add("ornament big margin", orn, { baseMargin: 15, base: "flower" });
  add("ornament no margin", orn, { baseMargin: 0, base: "notched" });
  add("ornament too small", orn, { w: 8 });
  add("ornament hole too wide", orn, { hole: 40 });
  add("ornament hole too low", orn, { h: 12, hole: 12 });
  add("ornament door ignored", orn, { door: true });
  assert.ok(cases.length >= 60);
  // Rust's answers come in its own field order: the content is compared (numbers to 1e-9, as in cargo test)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(JSON.stringify(cases) + "\n", { level: 9 })); return; }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as typeof cases;
  assert.equal(cases.length, pinned.length);
  const near = (a: unknown, b: unknown, at: string): void => {
    if (typeof a === "number" && typeof b === "number") { assert.ok(Math.abs(a - b) <= 1e-9 * (1 + Math.abs(b)), `${at}: ${a} vs ${b}`); return; }
    if (Array.isArray(a) && Array.isArray(b)) { assert.equal(a.length, b.length, at + " length"); a.forEach((x, i) => near(x, b[i], `${at}[${i}]`)); return; }
    if (a && b && typeof a === "object" && typeof b === "object") {
      assert.deepEqual(Object.keys(a).sort(), Object.keys(b).sort(), at + " keys");
      for (const k of Object.keys(a)) near((a as any)[k], (b as any)[k], `${at}.${k}`);
      return;
    }
    assert.deepEqual(a, b, at);
  };
  cases.forEach((c, i) => { assert.deepEqual(c.o, pinned[i].o, c.name); near(c.want, pinned[i].want, c.name); });
});
