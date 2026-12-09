// Candy holders: TypeScript (src/candyHolder.ts) and Rust (src-tauri/src/candyholder.rs) must give the same holders –
// layers (front with windows and holding bar, middle layers with pockets placed where the wall is thickest or the text
// has room, back) and the fold strip (front, bends, floor, back, side bars, the folded profile and the bend cuts) – for
// round and rectangular fillings, one to six openings, every hanger, text, motifs, router corners and every message;
// plus the suggested size when it does not fit.
// Pinned in fixtures/candyholder-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test candy_holders
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { CANDY_DEFAULTS, type CandyOptions } from "../src/candyHolder.ts";
import { candyHolder, near } from "./rustGen.ts";
import type { OrnamentText } from "../src/ornament.ts";
import type { XY } from "../src/nameConnect.ts";
import { suggestSize } from "./camParts.ts";

const file = new URL("./fixtures/candyholder-cases.json.gz", import.meta.url);
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
const word: OrnamentText = { area: [[rect(0, 0, 3, 10)], [rect(5, 0, 8, 10), rect(6, 2, 7, 8).reverse()], [rect(10, 0, 13, 10)], [rect(15, 0, 22, 3)]], lines: [] };
const single: OrnamentText = { area: [], lines: [{ pts: [[0, 10], [8, 10], [0, 0], [8, 0]], closed: false }] };
const { theme: _t, text: _x, line2: _l, font: _f, bold: _b, ...base } = CANDY_DEFAULTS;

test("candy holders: pinned result for Rust (candyholder-cases.json.gz)", () => {
  const holders: { name: string; job: { o: CandyOptions; text: OrnamentText }; want: unknown }[] = [];
  const add = (name: string, more: Partial<CandyOptions>, text: OrnamentText = { area: [], lines: [] }) => {
    const o = { ...base, ...more } as CandyOptions;
    let want: unknown;
    want = JSON.parse(JSON.stringify(candyHolder(o, text)));
    holders.push({ name, job: JSON.parse(JSON.stringify({ o, text })), want });
  };
  for (const build of ["layers", "flex"] as const) {
    for (const shape of ["ball", "heart", "star", "tree", "bell", "egg"] as const) add(`${build} ${shape}`, { build, shape });
    add(`${build} rect fill`, { build, fill: "rect", fillW: 40, fillH: 20, depth: 9 });
    add(`${build} with text`, { build, size: 110 }, word);
    add(`${build} single-line text`, { build, size: 110 }, single);
    add(`${build} scored text`, { build, size: 110, inner: "score" }, word);
    add(`${build} bar`, { build, bar: true, barH: 6 });
    add(`${build} thin bar`, { build, bar: true, barH: 2 });
    add(`${build} tall bar`, { build, bar: true, barH: 40 });
    add(`${build} ring hanger`, { build, hanger: "ring" });
    add(`${build} no hanger`, { build, hanger: "none" });
    add(`${build} router`, { build, router: true, fill: "rect" });
    add(`${build} deco stars`, { build, deco: "stars", size: 120 } as Partial<CandyOptions>);
    add(`${build} too small`, { build, size: 30 });
    add(`${build} topper`, { build, topper: "bow" } as Partial<CandyOptions>);
  }
  for (const count of [2, 3, 4, 5, 6]) add(`layers ${count} openings`, { build: "layers", count, diameter: 18, size: 140 });
  add("layers 3 rect with text", { build: "layers", count: 3, fill: "rect", fillW: 22, fillH: 14, size: 150 }, word);
  add("layers deep", { build: "layers", depth: 40, thickness: 3 });
  add("layers too deep", { build: "layers", depth: 120, thickness: 3, size: 200 });
  add("layers star 7", { build: "layers", shape: "star", points: 7, size: 130 });
  add("flex 2 openings", { build: "flex", count: 2, diameter: 20, size: 120 });
  add("flex short bend", { build: "flex", bandLen: 4 });
  add("flex long bend", { build: "flex", bandLen: 40, size: 120 });
  add("flex thick", { build: "flex", thickness: 6, size: 140 });
  // near the limits and with text on other shapes (the text decides between the pocket places)
  add("rect fill loose clearance", { build: "layers", fill: "rect", fillW: 30, fillH: 16, clearance: 1 });
  add("bar exactly as tall", { build: "layers", bar: true, barH: 30.5 });
  add("layers nine middle", { build: "layers", depth: 26 });
  for (const shape of ["heart", "bell", "egg", "star", "tree"] as const) add(`layers ${shape} with text`, { build: "layers", shape, size: 120 }, word);
  add("layers 2 with text", { build: "layers", count: 2, diameter: 22, size: 140 }, word);
  add("layers 4 with text", { build: "layers", count: 4, diameter: 18, size: 160, fill: "rect", fillW: 20, fillH: 14 }, word);
  for (const deco of ["hearts", "dots", "mixed", "flakes"]) add(`layers deco ${deco}`, { build: "layers", deco, size: 130, count: 2, diameter: 20 } as Partial<CandyOptions>);
  add("flex deco with text", { build: "flex", deco: "hearts", size: 130 } as Partial<CandyOptions>, word);
  add("flex tiny praline", { build: "flex", diameter: 4 });
  for (const size of [34, 38, 42, 46, 50]) add(`flex deep floor ${size}`, { build: "flex", fill: "rect", fillW: 15, fillH: 15, depth: 40, size });
  add("odd numbers", { build: "layers", size: 97.3, thickness: 2.7, diameter: 27.7, clearance: 0.37, holeD: 3.3, depth: 7.7 });
  const sizes: { name: string; o: CandyOptions; want: unknown }[] = [];
  for (const [name, more] of [["layers big pralines", { build: "layers", diameter: 60, size: 60 }], ["flex big pralines", { build: "flex", diameter: 60, size: 60 }],
    ["layers four", { build: "layers", count: 4, diameter: 30, size: 80 }], ["layers fits", { build: "layers" }]] as [string, Partial<CandyOptions>][]) {
    const o = { ...base, ...more } as CandyOptions;
    sizes.push({ name, o, want: suggestSize(o) });
  }
  assert.ok(holders.length >= 30 && holders.filter(h => (h.want as { ok?: boolean }).ok).length >= 15);
  const out = JSON.stringify({ holders, sizes }) + "\n";
  // only Rust makes them now: its answers come in its own field order – the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
