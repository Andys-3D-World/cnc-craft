// Fold boxes: TypeScript (src/foldBox.ts) and Rust (src-tauri/src/foldbox.rs) must give the same box – outline, slots,
// window and hole, fold lines and perforation, panels, flaps and locks, sizes, errors and warnings – for both styles,
// inner and outer sizes, with and without locks, flaps too long, too thick or too small material.
// Pinned in fixtures/foldbox-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test fold_boxes
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { FoldBoxOptions } from "../src/foldBox.ts";
import { foldBox, near } from "./rustGen.ts";

const file = new URL("./fixtures/foldbox-cases.json.gz", import.meta.url);
const base: FoldBoxOptions = { style: "tuck", width: 80, depth: 50, height: 120, outside: false, thickness: 0.5, flap: 15, clearance: 0.2, lock: true,
  windowW: 0, windowH: 0, hangD: 0, foldOut: "score" };

test("fold box: pinned result for Rust (foldbox-cases.json.gz)", () => {
  const cases: { name: string; o: FoldBoxOptions; want: unknown }[] = [];
  const add = (name: string, more: Partial<FoldBoxOptions>) => { const o = { ...base, ...more }; cases.push({ name, o, want: JSON.parse(JSON.stringify(foldBox(o))) }); };
  for (const style of ["tuck", "tray"] as const) for (const lock of [true, false]) for (const outside of [false, true]) add(`${style} lock ${lock} outside ${outside}`, { style, lock, outside });
  for (const style of ["tuck", "tray"] as const) {
    add(`${style} window`, { style, windowW: 30, windowH: 40 });
    add(`${style} window too big`, { style, windowW: 300, windowH: 400 });
    add(`${style} half window`, { style, windowW: 30 });
    add(`${style} hang hole`, { style, hangD: 6 });
    add(`${style} hang hole too big`, { style, hangD: 90 });
    add(`${style} long flap`, { style, flap: 80 });
    add(`${style} short flap`, { style, flap: 5 });
    add(`${style} thick`, { style, thickness: 2, width: 120, depth: 90, height: 150 });
    add(`${style} small and short`, { style, width: 20, depth: 20, height: 25, flap: 4 });
    add(`${style} low`, { style, height: 30, depth: 120 });
  }
  add("too thick", { thickness: 4 });
  add("no thickness", { thickness: 0 });
  add("too small", { width: 10 });
  add("thick for size", { thickness: 2.5, width: 20, depth: 20, height: 20 });
  add("flap too short", { flap: 2 });
  add("narrow seam", { width: 15, depth: 15, height: 40, lock: true, flap: 30 });
  add("odd sizes", { width: 73.3, depth: 41.7, height: 97.1, thickness: 0.4, clearance: 0.15, flap: 13.3, windowW: 21.5, windowH: 33.3, hangD: 4.5 });
  add("thin warning", { thickness: 1.8, width: 100, depth: 70, height: 130 });
  add("loose fit", { clearance: 0.5, lock: true });
  add("loose fit tray", { style: "tray", clearance: 0.5, lock: true });
  add("seam just below two locks", { height: 39, lock: true });
  add("seam just above two locks", { height: 45, lock: true });
  add("seam with two locks", { height: 52, lock: true });
  assert.ok(cases.length >= 25);
  // only Rust makes the fold box now: its answers come in its own field order – the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(JSON.stringify(cases) + "\n", { level: 9 })); return; }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as typeof cases;
  assert.equal(cases.length, pinned.length);
  cases.forEach((c, i) => near(c.want, pinned[i].want, c.name));
});
