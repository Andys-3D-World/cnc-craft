// Ornament generator: TypeScript (src/ornament.ts) and Rust (src-tauri/src/ornament.rs) must give the same ornament –
// every shape (also season shapes and an own shape), hole or ring, toppers, border line, cut-out motifs, the name
// engraved, cut out, in a band, as lines, as its own part or upright, and two layers (frame with landscape in front of
// a base plate) or only the frame. The name comes as an area or as single lines, like from the window's font tracing.
// Pinned in fixtures/ornament-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test ornament
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { MultiPolygon } from "polygon-clipping";
import { ORNAMENT_SHAPES, ORNAMENT_TOPPERS, ORNAMENT_DECOS, type OrnamentOptions, type OrnamentText } from "../src/ornament.ts";
import type { XY } from "../src/nameConnect.ts";
import { ornament, near, rust } from "./rustGen.ts";

const file = new URL("./fixtures/ornament-cases.json.gz", import.meta.url);
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
const ring = (cx: number, cy: number, r: number, n = 24, rx = r): XY[] => { const p = Array.from({ length: n }, (_, i) => [cx + rx * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)] as XY); return [...p, p[0]]; };
/** a word like "Oli": an O with its hole, an l, an i with a dot and a g that reaches below the line */
const word = (dx = 0, dy = 0): MultiPolygon => [
  [ring(4 + dx, 5 + dy, 5, 24, 4), ring(4 + dx, 5 + dy, 3, 24, 2).reverse()],
  [rect(9.5 + dx, 0 + dy, 11 + dx, 12 + dy)],
  [rect(12.5 + dx, 0 + dy, 14 + dx, 7 + dy)],
  [ring(13.25 + dx, 9 + dy, 0.9, 12)],
  [[[15 + dx, -3 + dy], [19 + dx, -3 + dy], [19 + dx, 7 + dy], [15 + dx, 7 + dy], [15 + dx, -3 + dy]]],
];
const text: OrnamentText = { area: word(), lines: [] };
const twoLines: OrnamentText = { area: [...word(), ...word(2, -16)], lines: [] };
const single: OrnamentText = { area: [], lines: [{ pts: [[0, 0], [3, 10], [6, 0]], closed: false }, { pts: ring(10, 5, 4).slice(0, -1), closed: true }, { pts: [[15, 0], [15, 10], [20, 10]], closed: false }] };
const base: OrnamentOptions = { shape: "ball", size: 80, points: 5, hanger: "hole", holeD: 4, inner: "engrave", textSize: 100, border: false, deco: "none" };

test("ornament: pinned result for Rust (ornament-cases.json.gz)", () => {
  const cases: { name: string; job: { o: OrnamentOptions; text: OrnamentText }; want: unknown }[] = [];
  const add = (name: string, more: Partial<OrnamentOptions>, t: OrnamentText = text) => {
    const o = { ...base, ...more };
    let want: unknown;
    want = JSON.parse(JSON.stringify(ornament(o, t)));
    cases.push({ name, job: { o, text: t }, want });
  };
  for (const shape of ORNAMENT_SHAPES) add(`shape ${shape}`, { shape, size: 60 });
  for (const points of [5, 8, 12, 0]) add(`star ${points}`, { shape: "star", points });
  for (const inner of ["engrave", "cut", "band", "score", "layer"] as const) add(`name ${inner}`, { inner, shape: "arch" });
  add("band two lines", { inner: "band", textLines: 2 }, twoLines);
  add("single line font", { inner: "engrave" }, single);
  add("upright name", { vertical: true, shape: "tree", inner: "cut" });
  add("no name", {}, { area: [], lines: [] });
  for (const hanger of ["ring", "none"] as const) add(`hanger ${hanger}`, { hanger, shape: "bell" });
  add("hole too big for the shape", { shape: "butterfly", holeD: 9 });
  add("border", { border: true, shape: "heart" });
  for (const topper of ORNAMENT_TOPPERS) if (topper !== "none") add(`topper ${topper}`, { topper, shape: "ball", size: 70 });
  for (const deco of ORNAMENT_DECOS) if (deco !== "none") add(`deco ${deco}`, { deco, shape: "arch", size: 90, textSize: 60 });
  add("deco with border and ring", { deco: "mixed", border: true, hanger: "ring", shape: "star", points: 6, size: 100 });
  for (const scene of ["none", "village", "trees", "halloween"] as const) add(`two layers ${scene}`, { layers: 2, scene, seed: 4, inner: "cut" });
  add("two layers engraved name", { layers: 2, scene: "gifts", inner: "engrave", deco: "stars" });
  add("two layers lines", { layers: 2, scene: "hills", inner: "score", border: true });
  add("two layers own part", { layers: 2, inner: "layer", shape: "heart" });
  add("two layers upright", { layers: 2, vertical: true, inner: "band", shape: "arch" });
  add("two layers two lines", { layers: 2, inner: "cut", textLines: 2 }, twoLines);
  add("frame only", { layers: 3, scene: "easter", inner: "engrave" });
  add("frame only single line", { layers: 3 }, single);
  add("own shape", { customArea: [[rect(-30, 0, 30, 50)], [ring(0, 60, 15)]], shape: "ball" });
  add("small", { size: 8, holeD: 1 });
  add("very small name", { textSize: 10 });
  add("big hole in a small star", { shape: "star", size: 20, holeD: 8 });
  add("two layers two lines without count", { layers: 2, inner: "cut" }, twoLines);
  assert.ok(cases.length >= 40);
  const out = JSON.stringify(cases) + "\n";
  // only Rust makes them now: its answers come in its own field order – the content is compared (numbers to 1e-9);
  // the cases in LOOSE (as in the Rust file) only by Rust's own looser comparison, like `cargo test`
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  const LOOSE = new Set<string>(["two layers none", "two layers village", "two layers trees", "two layers halloween", "two layers engraved name", "two layers lines", "two layers two lines", "frame only", "frame only single line", "two layers two lines without count"]);
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as typeof cases;
  assert.equal(cases.length, pinned.length);
  cases.forEach((c, i) => {
    if (!LOOSE.has(c.name)) { near(c.want, pinned[i].want, c.name); return; }
    assert.deepEqual(rust<{ diff: unknown }>("ornament_check", { job: c.job, want: pinned[i].want }), { diff: null }, c.name);
  });
});
