// Small calculations (tool fit of a font, cutter load, cost) are done only in Rust (src-tauri/src/calcops.rs; the
// wrappers in src/editor/fontFit.ts, src/cutLoad.ts, src/costCore.ts ask the WebAssembly). The answers were pinned in
// tests/fixtures/calcops-cases.json.gz while TypeScript calculated too; `cargo test same_small_calcs` compares as well.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/calcOpsRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { largestTool } from "../src/editor/fontFit.ts";
import { type LoadTool } from "../src/calcOpsRust.ts";
import { calcCost, type CostOptions } from "../src/costCore.ts";
import { maskRuns } from "../src/calcOpsRust.ts";
import { near } from "./rustGen.ts";
import { cutLoad } from "./camParts.ts";

const file = new URL("./fixtures/calcops-cases.json.gz", import.meta.url);
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v));

test("mask runs: start with zeros, alternate", () => {
  assert.deepEqual(maskRuns(new Uint8Array([0, 0, 1, 1, 1, 0])), [2, 3, 1]);
  assert.deepEqual(maskRuns(new Uint8Array([1, 1, 0])), [0, 2, 1]);
  assert.deepEqual(maskRuns(new Uint8Array([])), [0]);
  assert.deepEqual(maskRuns(new Uint8Array([0, 5, 0])), [1, 1, 1]);
});

test("small calculations: pinned result for Rust (calcops-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  // ---- does the cutter fit the letters? ----
  const lt = (name: string, w: number, h: number, paint: (x: number, y: number) => boolean, share = 0.93) => {
    const mask = new Uint8Array(w * h);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) mask[y * w + x] = paint(x, y) ? 1 : 0;
    add("largestTool: " + name, { op: "largestTool", w, h, runs: maskRuns(mask), share }, largestTool(mask, w, h, share));
  };
  lt("bar 10 px", 60, 30, (x, y) => x >= 5 && x < 55 && y >= 10 && y < 20);
  lt("ring", 80, 80, (x, y) => { const r = Math.hypot(x - 40, y - 40); return r >= 20 && r < 32; });
  lt("L shape", 70, 70, (x, y) => (x >= 10 && x < 20 && y >= 5 && y < 60) || (x >= 10 && x < 60 && y >= 50 && y < 60));
  lt("thin and thick", 90, 40, (x, y) => (x >= 5 && x < 40 && y >= 5 && y < 35) || (x >= 45 && x < 85 && y >= 18 && y < 21));
  lt("thin and thick, half the area", 90, 40, (x, y) => (x >= 5 && x < 40 && y >= 5 && y < 35) || (x >= 45 && x < 85 && y >= 18 && y < 21), 0.5);
  lt("diagonal stroke", 60, 60, (x, y) => Math.abs(x - y) < 3 && x > 4 && x < 56);
  lt("one pixel", 9, 7, (x, y) => x === 4 && y === 3);
  lt("empty", 20, 10, () => false);
  lt("all filled", 15, 12, () => true);
  lt("one row", 40, 1, (x) => x > 3 && x < 30);
  lt("one column", 1, 25, (_x, y) => y > 2);
  lt("letter-like blob", 120, 60, (x, y) => {
    const o = Math.hypot((x - 30) / 1.2, y - 30) < 22 && Math.hypot((x - 30) / 1.2, y - 30) >= 13;
    const bar = x >= 70 && x < 78 && y >= 8 && y < 52, top = x >= 62 && x < 100 && y >= 8 && y < 15;
    return o || bar || top;
  });
  lt("whole area needed", 50, 30, (x, y) => x >= 5 && x < 45 && y >= 5 && y < 25, 1);
  lt("bar 10 px, whole area", 60, 30, (x, y) => x >= 5 && x < 55 && y >= 10 && y < 20, 1);
  lt("bar 11 px, whole area", 60, 31, (x, y) => x >= 5 && x < 55 && y >= 10 && y < 21, 1);

  // ---- load on the cutter ----
  const cl = (name: string, tool: Partial<LoadTool>, material: string, rec: { fz: number; stepZ: number }, spindleW = 0, maxRpm = 0) => {
    const tl: LoadTool = { type: "endmill", diameter: 6, flutes: 2, fluteLen: 20, rpm: 18000, feedrate: 1200, stepZ: 2, ...tool };
    add("cutLoad: " + name, { op: "cutLoad", tool: tl, material, rec, spindleW, maxRpm }, cutLoad(tl, material, rec, spindleW, maxRpm));
  };
  cl("wood, no power", {}, "wood", { fz: 0.05, stepZ: 3 });
  cl("alu with spindle", {}, "alu", { fz: 0.03, stepZ: 1 }, 800, 24000);
  cl("steel, too much", { feedrate: 900, stepZ: 3, rpm: 12000 }, "steel", { fz: 0.02, stepZ: 0.5 }, 500, 24000);
  cl("stainless, no max rpm", { diameter: 4, flutes: 3, feedrate: 300 }, "stainless", { fz: 0.01, stepZ: 0.3 }, 1500);
  cl("rubbing", { feedrate: 100 }, "alu", { fz: 0.03, stepZ: 1 });
  cl("deeper than the flutes", { stepZ: 25, fluteLen: 20 }, "copper", { fz: 0.02, stepZ: 1 });
  cl("ball, odd flutes", { type: "ball", flutes: 2.6 }, "brass", { fz: 0.02, stepZ: 1 });
  cl("no flutes given", { flutes: 0 }, "alu", { fz: 0, stepZ: 0 });
  cl("tiny feed", { feedrate: 0.001 }, "steel", { fz: 0.02, stepZ: 1 });
  cl("v-bit has no load", { type: "vbit" as any }, "alu", { fz: 0.03, stepZ: 1 });
  cl("no rpm", { rpm: 0 }, "alu", { fz: 0.03, stepZ: 1 });
  cl("unknown material", { type: "bullnose" }, "toString", { fz: 0.03, stepZ: 1 });
  cl("no flute length, no spindle given", { fluteLen: undefined as any, stepZ: 30 }, "alu", { fz: 0.03, stepZ: 1 }, undefined, undefined);
  // limit cases (found with a fault check on calcops.rs): just over and under each warning
  cl("feed 0.35 of the advice: rubbing", { feedrate: 0.35 * 0.03 * 18000 * 2 }, "alu", { fz: 0.03, stepZ: 1 });
  cl("feed 2.5 times the advice: too fast", { feedrate: 2.5 * 0.03 * 18000 * 2 }, "alu", { fz: 0.03, stepZ: 1 });
  cl("depth 2.5 times the advice: too deep", { stepZ: 2.5 }, "alu", { fz: 0.03, stepZ: 1 });
  cl("no flute length, deep cut", { fluteLen: 0, stepZ: 5 }, "alu", { fz: 0.03, stepZ: 3 });
  cl("power between low and high value", {}, "alu", { fz: 0.03, stepZ: 1 }, 400, 0);
  cl("faster than the spindle's top speed", { rpm: 30000 }, "steel", { fz: 0.02, stepZ: 1 }, 2000, 24000);

  // ---- cost of a job ----
  const co = (name: string, timeS: number, areaM2: number, more: Partial<CostOptions> = {}) => {
    const o: CostOptions = {
      machineRate: 3, matPrice: 15, matArea: "parts", waste: 15, setupMin: 10, pieceMin: 5, laborRate: 20, extra: 0, qty: 1, markup: 30,
      currency: "€", prices: [], matName: "", tiersOn: false, tiers: [{ qty: 10, markup: 25 }, { qty: 50, markup: 20 }, { qty: 100, markup: 15 }], ...more
    };
    add("cost: " + name, { op: "cost", timeS, areaM2, o }, calcCost(timeS, areaM2, o));
  };
  co("one piece", 1234.5, 0.042);
  co("ten pieces, no tiers", 600, 0.1, { qty: 10 });
  co("ten pieces, tiers", 600, 0.1, { qty: 10, tiersOn: true });
  co("55 pieces, tiers", 75, 0.013, { qty: 55, tiersOn: true, extra: 0.35 });
  co("150 pieces, tiers out of order", 75, 0.013, { qty: 150, tiersOn: true, tiers: [{ qty: 100, markup: 15 }, { qty: 10, markup: 25 }, { qty: 0, markup: 5 }] });
  co("tiers on, below the first", 75, 0.013, { qty: 5, tiersOn: true });
  co("qty rounded", 100, 0.02, { qty: 2.5 });
  co("qty zero", 100, 0.02, { qty: 0 });
  co("no waste, no markup", 3600, 1, { waste: 0, markup: 0, laborRate: 0 });
  co("tier of one does not count", 10, 0.001, { qty: 3, tiersOn: true, tiers: [{ qty: 1, markup: 99 }] });

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
