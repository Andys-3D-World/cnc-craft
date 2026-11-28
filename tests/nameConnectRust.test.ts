// Shared area building blocks of the decoration generators: TypeScript (src/nameConnect.ts) and Rust
// (src-tauri/src/nameconnect.rs) must give the same result – bounds, point in area, union (also of many nearly equal
// parts in packets), growing an area (with and without its holes), score lines where parts overlap, lines clipped to an
// area, outlines as lines, turning and scaling. Pinned in fixtures/nameconnect-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test nameconnect
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { MultiPolygon } from "polygon-clipping";
import { bounds, inRegion, union, unionMany, grow, overlapScores, clipLines, outlineLines, rotateArea, scaleLines, type ScoreLine, type XY } from "../src/nameConnect.ts";

const file = new URL("./fixtures/nameconnect-cases.json.gz", import.meta.url);
const ring = (cx: number, cy: number, r: number, n = 32, rx = r): XY[] => { const p = Array.from({ length: n }, (_, i) => [cx + rx * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)] as XY); return [...p, p[0]]; };
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
// letters made of rings: an O (ring with hole), an I, an L, overlapping like a joined name
const O: MultiPolygon = [[ring(10, 10, 10), ring(10, 10, 6).reverse()]];
const I: MultiPolygon = [[rect(17, 0, 21, 20)]];
const L: MultiPolygon = [[[[24, 0], [36, 0], [36, 4], [28, 4], [28, 20], [24, 20], [24, 0]]]];
const heart: MultiPolygon = [[Array.from({ length: 41 }, (_, i) => { const t = (i % 40) / 40 * 2 * Math.PI; return [30 + 0.6 * 16 * Math.sin(t) ** 3, 12 + 0.6 * (13 * Math.cos(t) - 5 * Math.cos(2 * t) - 2 * Math.cos(3 * t) - Math.cos(4 * t))] as XY; })]];

test("nameConnect building blocks: pinned result for Rust (nameconnect-cases.json.gz)", () => {
  const cases: { name: string; fn: string; args: Record<string, unknown>; want: unknown }[] = [];
  const add = (name: string, fn: string, args: Record<string, unknown>, run: () => unknown) => {
    let want: unknown;
    try { want = JSON.parse(JSON.stringify(run())); } catch (e) { want = { err: e instanceof TypeError ? "TypeError" : String((e as Error).message) }; }
    cases.push({ name, fn, args, want });
  };
  const name = [O, I, L, heart];
  add("bounds name", "bounds", { m: union(name) }, () => bounds(union(name)));
  add("bounds empty", "bounds", { m: [] }, () => bounds([]));
  for (const [x, y] of [[10, 10], [4.5, 10], [19, 5], [26, 10], [40, 40], [30, 12]]) add(`in region ${x},${y}`, "inRegion", { m: union(name), x, y }, () => inRegion(union(name), x, y));
  add("union name", "union", { list: name }, () => union(name));
  add("union with empty", "union", { list: [[], O, []] }, () => union([[], O, []]));
  add("union nothing", "union", { list: [] }, () => union([]));
  const many: MultiPolygon[] = Array.from({ length: 40 }, (_, i) => [[ring(i * 1.5, Math.sin(i) * 2, 2 + (i % 3) * 0.0004, 12)]]);
  add("union many circles", "unionMany", { parts: many }, () => unionMany(many));
  add("union many same squares", "unionMany", { parts: Array.from({ length: 20 }, (_, i) => [[rect(i * 1e-4, 0, 10 + i * 1e-4, 10)]]) },
    () => unionMany(Array.from({ length: 20 }, (_, i) => [[rect(i * 1e-4, 0, 10 + i * 1e-4, 10)]])));
  for (const d of [0, 0.4, 1.5, 3]) for (const keepHoles of [false, true]) {
    add(`grow O ${d} ${keepHoles}`, "grow", { m: O, d, keepHoles }, () => grow(O, d, keepHoles));
    add(`grow name ${d} ${keepHoles}`, "grow", { m: union(name), d, keepHoles }, () => grow(union(name), d, keepHoles));
  }
  add("grow heart", "grow", { m: heart, d: 2.2, keepHoles: false }, () => grow(heart, 2.2, false));
  const ring29: MultiPolygon = [[ring(10, 10, 10, 29)]];
  add("grow ring at the simplify limit", "grow", { m: ring29, d: 0.4, keepHoles: true }, () => grow(ring29, 0.4, true));
  for (const margin of [0, 0.3, 1]) add(`overlap scores ${margin}`, "overlapScores", { parts: name, margin, minLen: 0.8 }, () => overlapScores(name, margin, 0.8));
  add("overlap scores apart", "overlapScores", { parts: [O, [[rect(50, 50, 60, 60)]]], margin: 0.3, minLen: 0.8 }, () => overlapScores([O, [[rect(50, 50, 60, 60)]]], 0.3, 0.8));
  add("overlap scores one", "overlapScores", { parts: [O], margin: 0.3, minLen: 0.8 }, () => overlapScores([O], 0.3, 0.8));
  const stack = [[[rect(0, 0, 20, 10)]], [[rect(5, 5, 15, 20)]], [[ring(10, 10, 4)]], [[rect(-5, 8, 25, 12)]]] as MultiPolygon[];
  add("overlap scores stacked", "overlapScores", { parts: stack, margin: 0.3, minLen: 0.5 }, () => overlapScores(stack, 0.3, 0.5));
  const lines: ScoreLine[] = [{ pts: [[-5, 10], [40, 10]], closed: false }, { pts: [[2, 2], [8, 2], [8, 8], [2, 8]], closed: true }, { pts: ring(10, 10, 8).slice(0, -1), closed: true }, { pts: [[20, -5], [20, 25], [30, 25]], closed: false }];
  for (const margin of [0, 0.5]) {
    add(`clip lines name ${margin}`, "clipLines", { lines, m: union(name), margin }, () => clipLines(lines, union(name), margin));
    add(`clip lines heart ${margin}`, "clipLines", { lines, m: heart, margin }, () => clipLines(lines, heart, margin));
  }
  add("outline lines", "outlineLines", { m: union(name) }, () => outlineLines(union(name)));
  for (const deg of [0, 15, 90, -33.3]) add(`rotate ${deg}`, "rotateArea", { m: union(name), deg }, () => rotateArea(union(name), deg));
  add("scale lines", "scaleLines", { lines, k: 1.75 }, () => scaleLines(lines, 1.75));
  assert.ok(cases.length >= 40);
  const text = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(text, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), text, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
