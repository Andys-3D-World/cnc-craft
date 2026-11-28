// Polygons combined: polygon-clipping (used by almost every generator) and its Rust twin (src-tauri/src/polyclip.rs)
// must give the same result for union, intersection, xor and difference – the same rings in the same order, point for
// point, or the same error. Random shapes (smooth, on a grid so that edges overlap and corners meet, nearly the same
// points), hand-made edge cases (holes, touching edges, repeated points, NaN, tiny and huge numbers, empty input) and
// the real calls of seven generators. Pinned in fixtures/polyclip-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test polyclip
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import polygonClipping from "polygon-clipping";
import { orient2d } from "robust-predicates";
import { clipPoints, clipResult, polyClipBody, type ClipCall, type ClipOp } from "../src/polyClipRust.ts";
import { gear, type GearOptions } from "../src/gear.ts";
import { joint, type JointOptions } from "../src/joints.ts";
import { shelf, type ShelfOptions } from "../src/shelf.ts";
import { divider, type DividerOptions } from "../src/divider.ts";
import { scene, type SceneOptions } from "../src/landscape.ts";
import { birdhousePanels, type BirdhouseOptions } from "../src/birdhouse.ts";
import { bridgeIslands } from "../src/stencilBridge.ts";

const file = new URL("./fixtures/polyclip-cases.json.gz", import.meta.url);
const OPS: ClipOp[] = ["union", "intersection", "xor", "difference"];
const pc = polygonClipping as unknown as Record<ClipOp, (...g: unknown[]) => unknown>;
type XY = [number, number];

function rng(seed: number) {
  return () => { seed |= 0; seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
const star = (r: () => number, cx: number, cy: number, n: number, r0: number, r1: number): XY[] =>
  Array.from({ length: n }, (_, i) => { const a = (i / n) * Math.PI * 2, d = r0 + (r1 - r0) * r(); return [cx + d * Math.cos(a), cy + d * Math.sin(a)] as XY; });
const gridRing = (r: () => number, n: number, size: number): XY[] => Array.from({ length: n }, () => [Math.floor(r() * size), Math.floor(r() * size)] as XY);

const cases: { name: string; body: string; want: unknown }[] = [];
function add(name: string, calls: ClipCall[]) {
  const body = polyClipBody(calls);
  assert.ok(body, name);
  cases.push({ name, body: Buffer.from(body).toString("base64"), want: calls.map(c => clipResult(() => pc[c.op](...c.geoms))) });
}
const all = (geoms: unknown[]): ClipCall[] => OPS.map(op => ({ op, geoms }));

test("polygon clipping: pinned result for Rust (polyclip-cases.json.gz)", () => {
  // hand-made shapes
  const sq = rect(0, 0, 10, 10), sq2 = rect(5, 5, 15, 15), right = rect(10, 0, 20, 10), corner = rect(10, 10, 20, 20);
  add("overlapping squares", all([[sq], [sq2]]));
  add("same square twice", all([[sq], [sq]]));
  add("shared edge", all([[sq], [right]]));
  add("shared corner", all([[sq], [corner]]));
  add("part of an edge shared", all([[sq], [rect(10, 3, 18, 7)]]));
  add("square with hole and the plug", all([[rect(0, 0, 30, 30), rect(10, 10, 20, 20)], [rect(10, 10, 20, 20)]]));
  add("hole touching the outside", all([[rect(0, 0, 30, 30), rect(0, 10, 20, 20)], [rect(5, 5, 25, 25)]]));
  add("nested three deep", all([[rect(0, 0, 50, 50), rect(10, 10, 40, 40)], [rect(20, 20, 30, 30)], [rect(22, 22, 28, 28)]]));
  add("three overlapping", all([[sq], [sq2], [rect(2, 8, 12, 20)]]));
  add("bow tie", all([[[[0, 0], [10, 10], [10, 0], [0, 10]]], [rect(2, -2, 8, 12)]]));
  add("spike and repeated points", all([[[[0, 0], [0, 0], [10, 0], [10, 10], [10, 10], [5, 10], [5, 20], [5, 10], [0, 10], [0, 0]]], [sq2]]));
  add("collinear points", all([[[[0, 0], [2, 0], [4, 0], [10, 0], [10, 5], [10, 10], [0, 10], [0, 5]]], [rect(4, -5, 6, 15)]]));
  add("flat ring and single point", all([[[[0, 0], [10, 0], [5, 0]]], [[[3, 3]]], [sq]]));
  add("polygon and multipolygon input", all([[sq], [[sq2], [rect(30, 30, 40, 40)]]]));
  add("one input only", all([[sq, rect(2, 2, 4, 4)]]));
  add("far apart", all([[sq], [rect(100, 100, 110, 110)]]));
  add("empty inputs", all([[], [sq]]));
  add("empty subject", all([[], []]));
  add("empty ring", all([[[[]]], [sq]]));
  add("empty polygon", all([[[sq], []], [sq2]]));
  add("NaN point", all([[[[0, 0], [10, NaN], [10, 10], [0, 10]]], [sq2]]));
  add("NaN everywhere", all([[[[NaN, NaN], [NaN, NaN], [1, 1]]], [sq]]));
  add("infinite point", all([[[[0, 0], [Infinity, 0], [10, 10]]], [sq]]));
  add("minus zero", all([[[[-0, -0], [10, -0], [10, 10], [-0, 10]]], [rect(-5, -5, 0, 0)]]));
  add("tiny numbers near zero", all([[[[1e-17, 0], [1, 1e-18], [1, 1], [-1e-17, 1]]], [[[[0, 0], [2e-16, 0.5], [0.5, 0.5]]]]]));
  add("huge numbers", all([[rect(1e12, 1e12, 1e12 + 10, 1e12 + 10)], [rect(1e12 + 5, 1e12 + 5, 1e12 + 15, 1e12 + 15)]]));
  add("one step apart", all([[rect(0, 0, 1, 1)], [rect(1 + 2 ** -52, 0, 2, 1)], [[[[1 - 2 ** -53, 0.5], [3, 0.2], [3, 0.8]]]]]));
  add("nearly the same points", all([[[[0, 0], [10, 1e-15], [10.000000000000002, 10], [0, 10]]], [[[[0, 0], [10, 0], [10, 10], [1e-14, 10]]]]]));
  add("crossing near a corner", all([[[[0, 0], [10, 0], [10, 10]]], [[[[10 - 1e-12, -5], [10 + 1e-12, 15], [20, 0]]]]]));
  add("many operands", [{ op: "union", geoms: Array.from({ length: 8 }, (_, i) => [rect(i * 3, 0, i * 3 + 5, 5)]) },
    { op: "intersection", geoms: Array.from({ length: 5 }, (_, i) => [rect(i, i, 20 - i, 20)]) },
    { op: "xor", geoms: Array.from({ length: 6 }, (_, i) => [rect(i, 0, i + 6, 6)]) },
    { op: "difference", geoms: [[rect(0, 0, 40, 10)], ...Array.from({ length: 6 }, (_, i) => [rect(i * 6 + 1, 2, i * 6 + 4, 8)])] }]);
  // random shapes
  const r = rng(7);
  for (let i = 0; i < 40; i++) {
    const n = 3 + Math.floor(r() * 25);
    add(`smooth ${i}`, all([[star(r, 0, 0, n, 5, 20)], [star(r, 8 * r() - 4, 8 * r() - 4, 3 + Math.floor(r() * 20), 3, 18)], ...(i % 3 ? [] : [[star(r, 5, 0, 12, 2, 10)]])]));
  }
  for (let i = 0; i < 60; i++) {
    const size = 3 + Math.floor(r() * 8);
    add(`grid ${i}`, all([[gridRing(r, 3 + Math.floor(r() * 6), size)], [gridRing(r, 3 + Math.floor(r() * 6), size)], ...(i % 4 ? [] : [[gridRing(r, 4, size), gridRing(r, 3, size)]])]));
  }
  for (let i = 0; i < 30; i++) {
    const rects = (k: number) => Array.from({ length: k }, () => { const x = Math.floor(r() * 10), y = Math.floor(r() * 10); return [rect(x, y, x + 1 + Math.floor(r() * 6), y + 1 + Math.floor(r() * 6))]; });
    add(`grid rects ${i}`, all([rects(1 + Math.floor(r() * 4)), rects(1 + Math.floor(r() * 4)), ...(i % 2 ? [] : [rects(2)])]));
  }
  for (let i = 0; i < 30; i++) {
    // corners nearly on top of each other and edges nearly on each other: rounding and snapping
    const base = star(r, 0, 0, 6 + Math.floor(r() * 10), 8, 12);
    const near = base.map(([x, y]) => [x + (r() - 0.5) * 1e-13 * (i % 3), y + (r() - 0.5) * 1e-13 * (i % 2)] as XY);
    const turned = base.map(([x, y]) => [x * Math.cos(1e-9 * i) - y * Math.sin(1e-9 * i), x * Math.sin(1e-9 * i) + y * Math.cos(1e-9 * i)] as XY);
    add(`nearly the same ${i}`, all([[base], [near], ...(i % 2 ? [[turned]] : [])]));
  }
  for (let i = 0; i < 30; i++) {
    // straight edges off the grid crossing slanted ones (the shortcut for vertical and horizontal lines)
    const x0 = r() * 10 - 5, y0 = r() * 10 - 5, w = 2 + r() * 8, h = 2 + r() * 8;
    add(`boxes and stars ${i}`, all([[star(r, 0, 0, 5 + Math.floor(r() * 12), 4, 9)], [rect(x0, y0, x0 + w, y0 + h)], ...(i % 3 ? [] : [[rect(x0 + w / 3, y0 - 1, x0 + w / 2, y0 + h + 1)]])]));
  }
  // vertical edges that start or end on another edge (T-junctions)
  const tri = [[0, 0], [10, 10], [20, 0]];
  add("vertical edges standing on slanted ones", all([[tri], [[[5, 5], [8, 5], [8, 12], [5, 12]]], [[[15, 5], [15, 12], [12, 12], [12, 8]]]]));
  add("vertical edges hanging from slanted ones", all([[tri], [[[3, 3], [3, -5], [6, -5], [6, 6]]], [[[14, 6], [17, 3], [17, -2], [14, -2]]]]));
  add("vertical edge on a vertical edge", all([[rect(0, 0, 10, 10)], [[[10, 2], [10, 8], [15, 5]]], [[[10, 4], [12, 12], [10, 12]]]]));
  add("square standing on a square", all([[sq], [rect(3, 10, 7, 20)], [rect(-2, 4, 3, 6)]]));
  add("vertical edges through a fan", all([[[[0, 0], [10, 1], [10, 2], [0, 3], [10, 4], [10, 5], [0, 6]]], [rect(2.5, -1, 7.5, 7)], [[[5, -2], [5, 8], [6, 8]]]]));
  // the real calls of generators
  const record = (name: string, make: () => unknown) => {
    const calls: ClipCall[] = [];
    const orig = { ...pc };
    for (const op of OPS) pc[op] = (...geoms: unknown[]) => {
      const n = clipPoints(geoms);
      if (n >= 0 && n <= 4000 && calls.length < 40) calls.push({ op, geoms: structuredClone(geoms) });
      return orig[op](...geoms);
    };
    try { make(); } finally { Object.assign(pc, orig); }
    assert.ok(calls.length > 0, `${name} uses polygon-clipping`);
    for (let i = 0; i < calls.length; i += 8) add(`${name} ${i / 8}`, calls.slice(i, i + 8));
  };
  const gearBase: GearOptions = { teeth: 20, module: 2, pressureAngle: 20, backlash: 0.1, shift: 0, bore: "round", boreD: 8, keyAuto: true, keyW: 3, keyDepth: 1.4, flat: 4.5, holes: 0, pair: false, teeth2: 30 };
  record("gear", () => { gear(gearBase); gear({ ...gearBase, teeth: 9, bore: "key", holes: 5, pair: true }); gear({ ...gearBase, bore: "dflat", teeth: 40, module: 1 }); });
  const jointBase: JointOptions = { kind: "finger", width: 100, thickness: 12, count: 5, lengthA: 80, lengthB: 80, tool: 6, clearance: 0.1, relief: "dogbone", angle: 10, depth: 15 };
  record("joint", () => { joint(jointBase); joint({ ...jointBase, kind: "dovetail", relief: "tbone" }); joint({ ...jointBase, relief: "none", count: 2 }); });
  const shelfBase: ShelfOptions = { width: 600, height: 800, depth: 250, shelves: 4, thickness: 18, bottom: 80, top: 30, overhang: 20, clearance: 0.3, tool: 0, relief: "dogbone", feet: false };
  record("shelf", () => { shelf(shelfBase); shelf({ ...shelfBase, tool: 6, feet: true, shelves: 2 }); });
  const dividerBase: DividerOptions = { width: 200, depth: 150, height: 60, outside: false, wall: 3, thickness: 3, cols: 4, rows: 3, colSizes: "", rowSizes: "", clearance: 0.2, gap: 0.5, kerf: 0, tool: 0, relief: "dogbone", dividerHeight: 0, outer: "none" };
  record("divider", () => { divider(dividerBase); divider({ ...dividerBase, outer: "tray", tool: 3 }); divider({ ...dividerBase, outer: "frame", cols: 2, rows: 1 }); });
  const sceneBase: SceneOptions = { x0: -40, x1: 40, bottom: -30, base: -15, hill: 4, item: 14, kind: "village", seed: 3 };
  record("landscape", () => { scene(sceneBase); scene({ ...sceneBase, kind: "trees", seed: 9 }); scene({ ...sceneBase, kind: "halloween", seed: 1 }); });
  const birdBase: BirdhouseOptions = { w: 120, d: 120, h: 180, t: 6, finger: 15, kerf: 0, pitch: 40, overhang: 20, hole: 32, perch: true, drain: true, vent: true, hang: true, door: false };
  record("birdhouse", () => { for (const [hanger, entrance] of [["tree", "clover"], ["crown", "tree"], ["wings", "circle"]] as const) birdhousePanels({ ...birdBase, w: 40, d: 34, h: 32, t: 3, finger: 8, pitch: 45, overhang: 4, hole: 14, drain: false, vent: false, hang: false, kind: "ornament", hanger, entrance, frame: true, base: "rect", baseMargin: 5 }); });
  const sheet = rect(0, 0, 100, 100).slice(0, 4), hole = rect(20, 20, 80, 80).slice(0, 4), mid = rect(40, 40, 60, 60).slice(0, 4);
  record("stencil bridges", () => { bridgeIslands([sheet, hole, mid], { width: 4, count: 1, angle: 90, outerIsPart: true }); bridgeIslands([sheet, hole, mid], { width: 3, count: 3, angle: 30, outerIsPart: true }); });

  // orient2d by itself: points nearly on one line at every scale, where the exact (adaptive) part decides
  const r2 = rng(11), orient: number[][] = [];
  for (let i = 0; i < 400; i++) {
    const s = 10 ** Math.floor(r2() * 14 - 4);
    const ax = (r2() - 0.5) * s, ay = (r2() - 0.5) * s, dx = (r2() - 0.5) * s, dy = (r2() - 0.5) * s;
    const t1 = r2() * 3, t2 = r2() * 3;
    const bx = ax + dx * t1, by = ay + dy * t1;
    let cx = ax + dx * t2, cy = ay + dy * t2;
    if (i % 4 === 1) cy += Number.EPSILON * Math.abs(cy) * (r2() - 0.5) * 4;
    if (i % 4 === 2) cx += Number.EPSILON * Math.abs(cx) * (r2() - 0.5) * 64;
    if (i % 4 === 3) { cx = Math.fround(cx); cy = Math.fround(cy); }
    orient.push([ax, ay, bx, by, cx, cy, orient2d(ax, ay, bx, by, cx, cy)]);
    // exactly on one line (whole numbers), and one step off
    const [px, py, qx, qy] = [Math.round(ax), Math.round(ay), Math.round(dx), Math.round(dy)];
    if (i % 8 === 0) orient.push([px, py, px + qx, py + qy, px + 2 * qx, py + 2 * qy, orient2d(px, py, px + qx, py + qy, px + 2 * qx, py + 2 * qy)]);
    if (i % 8 === 4) { const cy2 = py + 2 * qy + Math.max(1, Math.abs(py + 2 * qy)) * Number.EPSILON; orient.push([px, py, px + qx, py + qy, px + 2 * qx, cy2, orient2d(px, py, px + qx, py + qy, px + 2 * qx, cy2)]); }
  }
  assert.ok(orient.filter(o => o[6] === 0).length >= 40 && orient.filter(o => o[6] !== 0).length > 400);

  const want = cases.flatMap(c => c.want as { ok?: unknown; err?: string }[]);
  assert.ok(cases.length >= 100 && want.some(w => w.err) && want.filter(w => w.ok).length > 500);
  const text = JSON.stringify([...cases, { name: "orient2d", orient }]) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(text, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), text, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
