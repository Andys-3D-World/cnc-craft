// Shared area building blocks of the decoration generators: Rust (src-tauri/src/nameconnect.rs, called from
// src/nameConnect.ts as WebAssembly) must give the pinned result – bounds, point in area, union (also of many nearly equal
// parts in packets), growing an area (with and without its holes), score lines where parts overlap, lines clipped to an
// area, outlines as lines, turning and scaling. Pinned in fixtures/nameconnect-cases.json.gz.
// The TypeScript copy is gone (only bounds and scaling stay in the window; point-in-area is the tests' own reference in
// geomCheck.ts); after a wanted change in
// nameconnect.rs write the new cases by hand or from Rust and run  cd src-tauri && cargo test nameconnect
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { rust, near } from "./rustGen.ts";
import type { MultiPolygon } from "polygon-clipping";
import { type ScoreLine, type XY } from "../src/nameConnect.ts";
import { inRegion, bounds, scaleLines } from "./geomCheck.ts";
import { union, unionMany, grow, overlapScores, clipLines, outlineLines, rotateArea } from "./camParts.ts"; // the tests' own reference (the program: only Rust)

const file = new URL("./fixtures/nameconnect-cases.json.gz", import.meta.url);
const ring = (cx: number, cy: number, r: number, n = 32, rx = r): XY[] => { const p = Array.from({ length: n }, (_, i) => [cx + rx * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)] as XY); return [...p, p[0]]; };
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
// letters made of rings: an O (ring with hole), an I, an L, overlapping like a joined name
const O: MultiPolygon = [[ring(10, 10, 10), ring(10, 10, 6).reverse()]];
const I: MultiPolygon = [[rect(17, 0, 21, 20)]];
const L: MultiPolygon = [[[[24, 0], [36, 0], [36, 4], [28, 4], [28, 20], [24, 20], [24, 0]]]];
const heart: MultiPolygon = [[Array.from({ length: 41 }, (_, i) => { const t = (i % 40) / 40 * 2 * Math.PI; return [30 + 0.6 * 16 * Math.sin(t) ** 3, 12 + 0.6 * (13 * Math.cos(t) - 5 * Math.cos(2 * t) - 2 * Math.cos(3 * t) - Math.cos(4 * t))] as XY; })]];

test("nameConnect building blocks: Rust gives the pinned result (nameconnect-cases.json.gz)", () => {
  // The cases were pinned from the former TypeScript copy; the same file is read by `cargo test nameconnect`.
  const cases: { name: string; fn: string; args: Record<string, any>; want: unknown }[] = JSON.parse(gunzipSync(readFileSync(file)).toString());
  assert.ok(cases.length >= 40);
  const ts: Record<string, (a: Record<string, any>) => unknown> = {
    bounds: a => bounds(a.m), inRegion: a => inRegion(a.m, a.x, a.y), union: a => union(a.list), unionMany: a => unionMany(a.parts),
    grow: a => grow(a.m, a.d, a.keepHoles), overlapScores: a => overlapScores(a.parts, a.margin, a.minLen),
    clipLines: a => clipLines(a.lines, a.m, a.margin), outlineLines: a => outlineLines(a.m), rotateArea: a => rotateArea(a.m, a.deg),
    scaleLines: a => scaleLines(a.lines, a.k),
  };
  for (const c of cases) {
    near(JSON.parse(JSON.stringify(rust("nameconnect_parts", { fn: c.fn, ...c.args }))), c.want, `${c.name} (Rust)`);
    // the functions the generators call (wrappers or the one-liners kept in TypeScript)
    let got: unknown;
    try { got = JSON.parse(JSON.stringify(ts[c.fn](c.args))); } catch (e) { got = { err: (e as Error).message }; }
    near(got, c.want, `${c.name} (window)`);
  }
  // the test shapes above still give the pinned arguments
  const byName = new Map(cases.map(c => [c.name, c]));
  near(byName.get("union name")!.args.list, JSON.parse(JSON.stringify([O, I, L, heart])), "args");
  near(byName.get("clip lines heart 0")!.args.m, JSON.parse(JSON.stringify(heart)), "args heart");
  assert.ok(ring && rect);
});
