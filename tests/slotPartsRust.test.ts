// Slot-together parts: TypeScript (src/shelf.ts) and Rust (src-tauri/src/slotparts.rs) must give the same shelf; the divider
// is only in Rust now (its TypeScript copy is deleted, the pinned answers stay the reference). Both must give the
// same result – the shelf with its sides, boards, cross slots, feet and dogbones; the divider with its long and cross
// strips, frame and base, own compartment sizes, kerf, dogbones, and the same errors and warnings.
// Pinned in fixtures/slotparts-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test slotparts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { shelf, type ShelfOptions } from "../src/shelf.ts";
import type { DividerOptions } from "../src/divider.ts";
import { divider, near } from "./rustGen.ts";

const file = new URL("./fixtures/slotparts-cases.json.gz", import.meta.url);
const sBase: ShelfOptions = { width: 600, height: 800, depth: 250, shelves: 4, thickness: 18, bottom: 80, top: 30, overhang: 20,
  clearance: 0.3, tool: 0, relief: "dogbone", feet: false };
const dBase: DividerOptions = { width: 200, depth: 150, height: 60, outside: false, wall: 3, thickness: 3, cols: 4, rows: 3, colSizes: "", rowSizes: "",
  clearance: 0.2, gap: 0.5, kerf: 0, tool: 0, relief: "dogbone", dividerHeight: 0, outer: "none" };

test("shelf and divider: pinned result for Rust (slotparts-cases.json.gz)", () => {
  const cases: { name: string; what: string; o: unknown; want: unknown }[] = [];
  const run = (f: () => unknown) => { try { return JSON.parse(JSON.stringify(f())); } catch (e) { return { err: e instanceof TypeError ? "TypeError" : String((e as Error).message) }; } };
  const sh = (name: string, more: Partial<ShelfOptions>) => { const o = { ...sBase, ...more }; cases.push({ name, what: "shelf", o, want: run(() => shelf(o)) }); };
  const dv = (name: string, more: Partial<DividerOptions>) => { const o = { ...dBase, ...more }; cases.push({ name, what: "divider", o, want: run(() => divider(o)) }); };
  sh("shelf default", {});
  for (const relief of ["dogbone", "tbone", "none"] as const) sh(`shelf mill ${relief}`, { tool: 6, relief });
  sh("shelf feet", { feet: true });
  sh("shelf feet mill", { feet: true, tool: 8, shelves: 3 });
  sh("shelf no room for feet", { feet: true, bottom: 20 });
  sh("shelf two boards", { shelves: 2, height: 400 });
  sh("shelf many boards", { shelves: 10, height: 300, thickness: 12 });
  sh("shelf no overhang", { overhang: 0 });
  sh("shelf negative overhang", { overhang: -5 });
  sh("shelf thin plywood", { thickness: 4, clearance: 0.1, width: 200, depth: 120, height: 300, bottom: 20, top: 15, tool: 3.175 });
  sh("shelf tool too big", { tool: 25 });
  sh("shelf small feet", { depth: 100, feet: true, bottom: 60 });
  sh("shelf close boards", { shelves: 22 });
  sh("shelf top board near the edge", { top: 10 });
  sh("shelf narrow", { width: 85 });
  sh("shelf odd sizes", { width: 537.4, height: 811.2, depth: 233.3, shelves: 5, thickness: 17.6, overhang: 13.7, tool: 6.35, feet: true });
  dv("divider default", {});
  for (const outer of ["none", "frame", "tray"] as const) for (const tool of [0, 3]) dv(`divider ${outer} tool ${tool}`, { outer, tool });
  for (const relief of ["tbone", "none"] as const) dv(`divider relief ${relief}`, { tool: 3, relief });
  dv("divider outside none", { outside: true });
  dv("divider outside frame", { outside: true, outer: "frame" });
  dv("divider outside tray", { outside: true, outer: "tray", kerf: 0.15 });
  dv("divider own widths with star", { colSizes: "40; 60; *", rowSizes: "30 * 30" });
  dv("divider own widths exact", { colSizes: "50;50;50;41", rows: 2 });
  dv("divider own widths stretched", { colSizes: "40 40", rowSizes: "70,5; 70" });
  dv("divider decimal comma", { colSizes: "33,3; 33,3; *", rowSizes: ".5; *" });
  dv("divider typo", { colSizes: "40; abc" });
  dv("divider zero size", { colSizes: "0; 50" });
  dv("divider trailing separator", { colSizes: "40.; 50" });
  dv("divider one compartment", { cols: 1, rows: 1 });
  dv("divider one compartment framed", { cols: 1, rows: 1, outer: "frame" });
  dv("divider one way", { cols: 5, rows: 1 });
  dv("divider too many", { cols: 80 });
  dv("divider wrong size", { thickness: 0 });
  dv("divider own height", { dividerHeight: 40, outer: "frame" });
  dv("divider taller than box", { dividerHeight: 80 });
  dv("divider low", { height: 5 });
  dv("divider laser kerf", { kerf: 0.2, outer: "tray" });
  dv("divider big kerf", { kerf: 2 });
  dv("divider tool too big", { tool: 5 });
  dv("divider slot wider than strip", { width: 4, depth: 4, cols: 2, rows: 2, gap: 0.5 });
  dv("divider nearly exact widths", { colSizes: "50;50;50;40.995" });
  dv("divider stretched odd", { colSizes: "40.27 40" });
  dv("divider thin compartments", { cols: 35 });
  dv("divider odd sizes", { width: 187.3, depth: 133.7, height: 47.9, thickness: 2.9, cols: 5, rows: 4, clearance: 0.13, tool: 2.5, outer: "frame" });
  assert.ok(cases.length >= 40);
  // the divider answers come from Rust in its own field order: the content is compared
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(JSON.stringify(cases) + "\n", { level: 9 })); return; }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as typeof cases;
  assert.equal(cases.length, pinned.length);
  cases.forEach((c, i) => { assert.deepEqual([c.name, c.what, c.o], [pinned[i].name, pinned[i].what, pinned[i].o]); near(c.want, pinned[i].want, c.name); });
});
