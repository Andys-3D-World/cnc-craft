// 3D slot ornaments: TypeScript (src/slotOrnament.ts) and Rust (slot_ornament in src-tauri/src/ornament.rs) must give
// the same two pieces – outline, slot from the top or the bottom, hanger, cut-out motifs kept away from the slot and the
// hole, border line. Pinned in fixtures/slotornament-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test slot_ornaments
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { SLOT_SHAPES, type SlotOrnamentOptions } from "../src/slotOrnament.ts";
import { slotOrnament, near } from "./rustGen.ts";

const file = new URL("./fixtures/slotornament-cases.json.gz", import.meta.url);
const base: SlotOrnamentOptions = { shape: "snowflake", size: 80, points: 5, t: 3, clear: 0.15, hanger: "hole", holeD: 4, deco: "none", border: false };

test("slot ornament: pinned result for Rust (slotornament-cases.json.gz)", () => {
  const cases: { name: string; o: SlotOrnamentOptions; want: unknown }[] = [];
  const add = (name: string, more: Partial<SlotOrnamentOptions>) => {
    const o = { ...base, ...more };
    let want: unknown;
    want = JSON.parse(JSON.stringify(slotOrnament(o)));
    cases.push({ name, o, want });
  };
  for (const shape of SLOT_SHAPES) add(`shape ${shape}`, { shape });
  for (const deco of ["stars", "flakes", "mixed", "dots"] as const) add(`deco ${deco}`, { deco, shape: "ball", size: 100 });
  add("border", { border: true, shape: "tree" });
  add("border and motifs", { border: true, deco: "hearts", shape: "heart", size: 90 });
  add("ring", { hanger: "ring", shape: "star", points: 7 });
  add("no hanger", { hanger: "none", shape: "bell" });
  add("thick plywood", { t: 6, clear: 0.3, shape: "egg" });
  add("tiny", { size: 10, t: 0.2, clear: -1 });
  assert.ok(cases.length >= 20);
  const out = JSON.stringify(cases) + "\n";
  // only Rust makes them now: its answers come in its own field order – the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
