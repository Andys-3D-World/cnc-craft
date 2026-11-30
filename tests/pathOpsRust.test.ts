// Path tools (src-tauri/src/pathops.rs): dedupe, simplify, perforate and spots are calculated only in Rust now (the
// functions in src/editor/dedupe.ts, simplify.ts, perforate.ts ask the WebAssembly); joining and exploding
// (joinExplode.ts, src/joinPaths.ts) still have a TypeScript copy. The answers were pinned in
// tests/fixtures/pathops-cases.json.gz while TypeScript did all of them; `cargo test same_path_ops` compares too.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/pathOpsRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { findDuplicates } from "../src/editor/dedupe.ts";
import { near } from "./rustGen.ts";
import { simplifyPath } from "../src/editor/simplify.ts";
import { perforate, spotsOnPath } from "../src/editor/perforate.ts";
import { joinOpen, explodePath, stretchPoints, type Box } from "../src/editor/joinExplode.ts";
import { joinChains } from "../src/joinPaths.ts";
import { chainsSummary, dedupeSummary, joinOpenSummary, path, pts, spotsSummary } from "../src/editor/pathOpsRust.ts";
import { MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/pathops-cases.json.gz", import.meta.url);

type XY = { x: number; y: number };
const P = (list: [number, number][]): XY[] => list.map(([x, y]) => ({ x: x * PX, y: y * PX }));
const rect = (x: number, y: number, w: number, h: number) => P([[x, y], [x + w, y], [x + w, y + h], [x, y + h]]);
const ring = (cx: number, cy: number, r: number, n: number, start = 0, noise = 0, rnd = () => 0.5) =>
  P(Array.from({ length: n }, (_, i) => {
    const a = start + (i / n) * 2 * Math.PI, rr = r + (rnd() - 0.5) * noise;
    return [cx + rr * Math.cos(a), cy + rr * Math.sin(a)] as [number, number];
  }));
// fixed random numbers (mulberry32), so the pinned file stays the same
const rng = (seed: number) => () => {
  seed |= 0; seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v));

test("path tools: pinned result for Rust (pathops-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  // ---- remove duplicates ----
  const dd = (name: string, paths: { pts: XY[]; closed: boolean }[], tolMm = 0.01) => {
    const items = paths.map((q, i) => ({ ref: i, path: q }));
    add("dedupe: " + name, { op: "dedupe", paths: paths.map(path), tol: tolMm * PX }, dedupeSummary(items, findDuplicates(items, tolMm * PX)));
  };
  const C = (q: XY[]) => ({ pts: q, closed: true }), O = (q: XY[]) => ({ pts: q, closed: false });
  dd("same rect twice", [C(rect(0, 0, 40, 20)), C(rect(0, 0, 40, 20))]);
  dd("same rect reversed, other start", [C(rect(0, 0, 40, 20)), C([...rect(0, 0, 40, 20)].reverse().slice(1).concat([...rect(0, 0, 40, 20)].reverse().slice(0, 1)))]);
  dd("rect shifted within tolerance", [C(rect(0, 0, 40, 20)), C(rect(0.005, 0, 40, 20))]);
  dd("rect shifted beyond tolerance", [C(rect(0, 0, 40, 20)), C(rect(0.005, 0, 40, 20))], 0.001);
  dd("two rects sharing an edge", [C(rect(0, 0, 40, 20)), C(rect(40, 0, 30, 20))]);
  dd("line on a rect edge", [C(rect(0, 0, 40, 20)), O(P([[5, 0], [30, 0]]))]);
  dd("line partly over a rect edge", [C(rect(0, 0, 40, 20)), O(P([[20, 0], [70, 0]]))]);
  dd("line over two edges", [C(rect(0, 0, 40, 20)), O(P([[-10, 0], [40, 0], [40, 30]]))]);
  dd("overlapping open lines", [O(P([[0, 0], [50, 0]])), O(P([[30, 0], [70, 0]]))]);
  dd("same open line twice", [O(P([[0, 0], [50, 10]])), O(P([[0, 0], [50, 10]]))]);
  dd("open line reversed", [O(P([[0, 0], [50, 10], [60, 30]])), O(P([[60, 30], [50, 10], [0, 0]]))]);
  dd("crossing lines", [C(rect(0, 0, 40, 20)), O(P([[20, -10], [20, 30]]))]);
  dd("polygon with another start", [C(ring(50, 50, 20, 64)), C(ring(50, 50, 20, 64).slice(17).concat(ring(50, 50, 20, 64).slice(0, 17)))]);
  dd("polygon with more points", [C(ring(50, 50, 20, 64)), C(ring(50, 50, 20, 128))], 0.05);
  dd("rect with extra points on its edges", [C(rect(0, 0, 40, 20)), C(P([[0, 0], [20, 0], [40, 0], [40, 10], [40, 20], [20, 20], [0, 20], [0, 10]]))]);
  dd("line with a zero-length step", [C(rect(0, 0, 40, 20)), O(P([[5, 0], [15, 0], [15, 0], [30, 0], [30, 8]]))]);
  dd("line along an edge with a small gap", [C(rect(0, 0, 40, 20)), O(P([[0, 0], [20, 0.004], [40, 0]])), O(P([[-5, 0], [45, 0]]))]);
  dd("only one usable", [O(P([[1, 1]])), O(P([[0, 0], [10, 0]]))]);
  dd("nothing usable", [O(P([[1, 1]])), C([])]);
  dd("large drawing", [C(rect(0, 0, 1200, 800)), O(P([[100, 0], [900, 0]])), O(P([[0, 400], [0, 900]])), C(rect(600, 300, 100, 100)), C(rect(600, 300, 100, 100))]);
  {
    const r = rng(7), segs: { pts: XY[]; closed: boolean }[] = [];
    for (let i = 0; i < 40; i++) {
      const x = Math.round(r() * 20) * 5, y = Math.round(r() * 20) * 5, h = r() < 0.5;
      segs.push(O(P(h ? [[x, y], [x + 5 * (1 + Math.round(r() * 3)), y]] : [[x, y], [x, y + 5 * (1 + Math.round(r() * 3))]])));
    }
    dd("random grid lines", segs);
    dd("random grid lines, wide tolerance", segs, 0.5);
  }
  // limit cases (found with a fault check on pathops.rs)
  dd("line just across a grid cell edge", [C(rect(0, 5, 40, 20)), O(P([[5, 5 - 0.002], [30, 5 - 0.002]]))]);
  dd("two rects with a tiny gap, line along both", [C(rect(0, 0, 10, 5)), C(rect(10.005, 0, 10, 5)), O(P([[0, 0], [20.005, 0]]))], 0.02);
  dd("two rects with a small gap, line along both", [C(rect(0, 0, 10, 5)), C(rect(10.03, 0, 10, 5)), O(P([[0, 0], [20.03, 0]]))]);
  dd("line just past the end of an edge", [C(rect(0, 0, 40, 20)), O(P([[0, 0], [40.02, 0]]))]);
  dd("line overlapping only 3 tolerances", [C(rect(0, 0, 40, 20)), O(P([[-10, 0], [0.03, 0]]))]);
  dd("shorter line on the kept part of a trimmed one", [C(rect(0, 0, 40, 20)), O(P([[20, 0], [70, 0]])), O(P([[50, 0], [60, 0]]))]);
  {
    // the same rect, but its edges drawn as a fine zigzag inside the tolerance: longer, still the same shape
    const zig: [number, number][] = [];
    const corners: [number, number][] = [[0, 0], [40, 0], [40, 20], [0, 20]];
    for (let e = 0; e < 4; e++) {
      const [ax, ay] = corners[e], [bx, by] = corners[(e + 1) % 4], n = Math.round(Math.hypot(bx - ax, by - ay) / 0.25);
      const nx = -(by - ay) / Math.hypot(bx - ax, by - ay), ny = (bx - ax) / Math.hypot(bx - ax, by - ay);
      for (let k = 0; k < n; k++) { const u = k / n, off = k === 0 ? 0 : (k % 2 ? 0.009 : -0.009); zig.push([ax + (bx - ax) * u + nx * off, ay + (by - ay) * u + ny * off]); }
    }
    dd("rect drawn as a fine zigzag", [C(rect(0, 0, 40, 20)), C(P(zig))]);
  }
  dd("rect with one corner cut by 0.02 mm", [C(rect(0, 0, 40, 20)), C(P([[0, 0], [40, 0], [40, 20], [0.02, 20], [0, 19.98]]))]);

  // ---- simplify ----
  const sp = (name: string, q: XY[], closed: boolean, tolMm: number) =>
    add("simplify: " + name, { op: "simplify", list: [path({ pts: q, closed })], tol: tolMm * PX }, [pts(simplifyPath(q, closed, tolMm * PX))]);
  const noisy = ring(50, 50, 20, 200, 0, 0.04, rng(3));
  sp("noisy circle", noisy, true, 0.05);
  sp("noisy circle, fine", noisy, true, 0.005);
  sp("noisy circle, coarse", noisy, true, 2);
  sp("rect with points on its edges", P([[0, 0], [10, 0], [20, 0.001], [40, 0], [40, 10], [40, 20], [20, 20], [0, 20], [0, 10]]), true, 0.05);
  sp("teardrop with one corner", P([[0, 0], ...Array.from({ length: 30 }, (_, i) => { const a = -Math.PI / 3 + (i / 29) * (5 * Math.PI / 3); return [20 + 10 * Math.cos(a), 10 * Math.sin(a)] as [number, number]; })]), true, 0.05);
  sp("thin sliver", P([[0, 0], [20, 0.01], [40, 0], [20, -0.01]]), true, 0.5);
  sp("triangle stays", P([[0, 0], [10, 0], [5, 8]]), true, 5);
  sp("same points", P([[1, 1], [1, 1], [1, 1], [1, 1], [1, 1]]), true, 0.05);
  {
    const r = rng(11);
    const wave = P(Array.from({ length: 150 }, (_, i) => [i * 0.5, Math.sin(i / 10) * 5 + (r() - 0.5) * 0.02] as [number, number]));
    sp("open wave", wave, false, 0.05);
    sp("open wave, coarse", wave, false, 1);
  }
  sp("open zigzag with corners", P([[0, 0], [5, 0.001], [10, 0], [10, 10], [15, 10.002], [20, 10], [20, 0]]), false, 0.05);
  sp("open two points", P([[0, 0], [10, 0]]), false, 0.05);
  sp("open with a spike back", P([[0, 0], [10, 0], [5, 0], [5, 5]]), false, 0.05);
  sp("short edges are not corners", P([[0, 0], [10, 0], [10.01, 0.01], [10.02, 0], [20, 0]]), false, 0.05);
  sp("bend of 35° is a corner", P([[0, 0], [10, 0], [10 + 10 * Math.cos(35 * Math.PI / 180), 10 * Math.sin(35 * Math.PI / 180)]]), false, 5);
  sp("point exactly at the tolerance", P([[0, 0], [5, 1], [10, 0]]), false, 1);
  {
    // a rect in 1 mm steps with a tolerance over 1 mm: no corners, two farthest points at the same distance
    const r: [number, number][] = [];
    for (let y = 0; y > -5; y--) r.push([0, y]);
    for (let x = 0; x < 20; x++) r.push([x, -5]);
    for (let y = -5; y < 5; y++) r.push([20, y]);
    for (let x = 20; x > 0; x--) r.push([x, 5]);
    for (let y = 5; y > 0; y--) r.push([0, y]);
    sp("stepped rect without corners", P(r), true, 1.5);
  }
  {
    // odd circle with exactly mirrored points: two points are the farthest from the first one
    const n = 21, half: [number, number][] = [];
    for (let k = 0; k <= (n - 1) / 2; k++) half.push([20 * Math.cos((2 * Math.PI * k) / n), 20 * Math.sin((2 * Math.PI * k) / n)]);
    const all = [...half, ...half.slice(1).reverse().map(([x, y]) => [x, -y] as [number, number])];
    sp("odd circle with mirrored points, coarse", P(all), true, 3);
  }

  // ---- perforate ----
  const pf = (name: string, q: XY[], closed: boolean, cutMm: number, gapMm: number) =>
    add("perforate: " + name, { op: "perforate", list: [path({ pts: q, closed })], cut: cutMm * PX, gap: gapMm * PX }, perforate(q, closed, cutMm * PX, gapMm * PX).map(pts));
  pf("open line", P([[0, 0], [100, 0]]), false, 5, 1);
  pf("open line, one piece", P([[0, 0], [12, 0]]), false, 10, 30);
  pf("open line shorter than a cut", P([[0, 0], [3, 0]]), false, 5, 1);
  pf("open line, no room for gaps", P([[0, 0], [10, 0]]), false, 6, 0.05);
  pf("open polyline", P([[0, 0], [10, 0], [10, 7], [3, 12], [0, 30]]), false, 2.5, 1.3);
  pf("closed rect", rect(0, 0, 40, 20), true, 5, 1);
  pf("closed circle", ring(0, 0, 15, 90), true, 3, 0.7);
  pf("closed with two points", P([[0, 0], [10, 0]]), true, 3, 1);
  pf("no cut", P([[0, 0], [10, 0]]), false, 0, 1);
  pf("no length", P([[2, 2], [2, 2]]), false, 3, 1);
  pf("open line, exactly two cuts", P([[0, 0], [10, 0]]), false, 5, 0.05);
  {
    // a point just after the start of the second cut (within 1e-9): it is not added twice
    const total = 100 * PX, cut = 5 * PX, gap = 1 * PX, n = Math.max(1, Math.round((total + gap) / (cut + gap))), g = (total - n * cut) / (n - 1);
    pf("point just after a cut starts", [{ x: 0, y: 0 }, { x: cut + g + 5e-10, y: 0 }, { x: total, y: 0 }], false, 5, 1);
  }

  // ---- spots on a path ----
  const so = (name: string, q: XY[], closed: boolean, count: number) =>
    add("spots: " + name, { op: "spots", path: path({ pts: q, closed }), count }, spotsSummary(spotsOnPath(q, closed, count)));
  so("open line, 1", P([[0, 0], [100, 0]]), false, 1);
  so("open line, 2", P([[0, 0], [100, 0]]), false, 2);
  so("open polyline, 7", P([[0, 0], [10, 0], [10, 7], [3, 12], [0, 30]]), false, 7);
  so("closed rect, 4", rect(0, 0, 40, 20), true, 4);
  so("closed rect, 7", rect(0, 0, 40, 20), true, 7);
  so("closed circle, 12", ring(0, 0, 15, 90), true, 12);
  so("double points at the spots", P([[0, 0], [10, 0], [10, 0], [20, 0], [20, 0], [20, 10]]), false, 3);
  so("fractional count", P([[0, 0], [10, 0]]), false, 2.5);
  so("count 0", P([[0, 0], [10, 0]]), false, 0);
  so("no length", P([[3, 3], [3, 3]]), false, 3);

  // ---- join into closed (joinPaths.ts) ----
  const jc = (name: string, items: XY[][], tolMm: number, keepGaps: boolean) => {
    const refs = items.map((_, i) => i);
    add("joinChains: " + name, { op: "joinChains", items: items.map(pts), tol: tolMm * PX, keepGaps }, chainsSummary(refs, joinChains(items.map((q, i) => ({ ref: refs[i], pts: q })), tolMm * PX, keepGaps)));
  };
  const square = [P([[0, 0], [40, 0]]), P([[40, 20], [40, 0]]), P([[0, 20], [40, 20]]), P([[0, 0], [0, 20]])];
  jc("square from four lines", square, 0.05, false);
  jc("square, keep gaps", square, 0.05, true);
  const gappy = [P([[0, 0], [40, 0]]), P([[40.03, 0], [40.03, 20]]), P([[40, 20.02], [0, 20.02]]), P([[0, 20], [0, 0.03]])];
  jc("small gaps", gappy, 0.05, false);
  jc("small gaps, keep gaps", gappy, 0.05, true);
  jc("gaps too big", gappy, 0.01, false);
  jc("there and back", [P([[0, 0], [40, 0]]), P([[40, 0], [0, 0]])], 0.05, false);
  jc("nearest end wins", [P([[0, 0], [40, 0]]), P([[40.04, 0], [40, 30]]), P([[40.01, 0], [20, 30]]), P([[20, 30], [0, 0]])], 0.05, false);
  jc("circle in pieces", [ring(0, 0, 10, 40).slice(0, 15), ring(0, 0, 10, 40).slice(14, 31), ring(0, 0, 10, 40).slice(30).concat(ring(0, 0, 10, 40).slice(0, 1))], 0.05, false);
  jc("already closed path", [P([[0, 0], [10, 0], [10, 10], [0, 0]])], 0.05, false);
  jc("one point in between", [P([[5, 5]]), ...square], 0.05, false);
  jc("two shapes", [...square, P([[100, 0], [120, 0]]), P([[120, 0], [110, 15]]), P([[110, 15], [100, 0]])], 0.05, false);
  jc("thin sliver is no shape", [P([[0, 0], [10, 0]]), P([[10, 0], [5, 0.0005]]), P([[5, 0.0005], [0, 0]])], 0.05, false);
  jc("triangle joined at the start", [P([[0, 0], [10, 0]]), P([[0, 0], [5, 8]]), P([[10, 0], [5, 8]])], 0.05, false);

  // ---- join, explode, stretch (joinExplode.ts) ----
  const jo = (name: string, items: XY[][], tolMm: number) => {
    const refs = items.map((_, i) => i);
    add("joinOpen: " + name, { op: "joinOpen", items: items.map(pts), tol: tolMm * PX }, joinOpenSummary(refs, joinOpen(items.map((q, i) => ({ ref: refs[i], pts: q })), tolMm * PX)));
  };
  jo("chain of three", [P([[0, 0], [10, 0]]), P([[20, 5], [10, 0]]), P([[20, 5], [30, 5]])], 0.05);
  jo("square", square, 0.05);
  jo("two chains", [P([[0, 0], [10, 0]]), P([[50, 0], [60, 0]]), P([[10, 0], [10, 10]]), P([[60, 0], [60, 10]])], 0.05);
  jo("join at the front", [P([[10, 0], [20, 0]]), P([[0, 0], [10, 0]]), P([[0, 0], [-10, 5]])], 0.05);
  jo("three meet in one point", [P([[0, 0], [10, 0]]), P([[10, 0], [10, 10]]), P([[10, 0], [20, -5]])], 0.05);
  jo("gap too big", [P([[0, 0], [10, 0]]), P([[10.1, 0], [20, 0]])], 0.05);
  jo("single point and line", [P([[3, 3]]), P([[0, 0], [10, 0]])], 0.05);
  jo("tiny line first", [P([[0, 0], [0.01, 0]]), P([[0.01, 0], [10, 0]])], 0.05);
  const ex = (name: string, list: { pts: XY[]; closed: boolean }[]) =>
    add("explode: " + name, { op: "explode", list: list.map(path) }, list.map(q => explodePath(q.pts, q.closed).map(s => pts(s))));
  ex("open polyline", [O(P([[0, 0], [10, 0], [10, 10], [0, 30]]))]);
  ex("closed rect", [C(rect(0, 0, 40, 20))]);
  ex("double points", [O(P([[0, 0], [10, 0], [10, 0], [10, 10]])), C(P([[0, 0], [10, 0], [10, 10], [0, 0]]))]);
  ex("empty and one point", [O([]), C([]), O(P([[1, 1]])), C(P([[1, 1]]))]);
  const st = (name: string, list: XY[][], b: Box, dx: number, dy: number) =>
    add("stretch: " + name, { op: "stretch", list: list.map(pts), box: b, dx, dy }, list.map(q => { const r = stretchPoints(q, b, dx, dy); return r ? pts(r) : null; }));
  st("right side longer", [rect(0, 0, 40, 20), P([[0, 10], [50, 10]])], { x0: 30 * PX, y0: -5 * PX, x1: 60 * PX, y1: 25 * PX }, 15 * PX, 0);
  st("box drawn the other way", [rect(0, 0, 40, 20)], { x0: 45 * PX, y0: 25 * PX, x1: 35 * PX, y1: 15 * PX }, -3 * PX, 4 * PX);
  st("nothing in the box", [rect(0, 0, 40, 20)], { x0: 100 * PX, y0: 100 * PX, x1: 110 * PX, y1: 110 * PX }, 5, 5);
  st("point on the box edge", [P([[0, 0], [10, 0]])], { x0: 10 * PX, y0: 0, x1: 20 * PX, y1: 5 * PX }, 2 * PX, 0);
  st("point on the top edge of the box", [P([[0, 5], [10, 5], [10, 0]])], { x0: 5 * PX, y0: -1 * PX, x1: 20 * PX, y1: 5 * PX }, 0, 3 * PX);

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
