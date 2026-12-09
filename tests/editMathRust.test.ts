// Edit calculations of src-tauri/src/editmath.rs: Bézier curves, distributing, line dimensions and finding parts are done
// only in Rust now (the functions in src/editor/bezierCore.ts, distribute.ts, lineDim.ts, parts.ts ask the WebAssembly);
// Print & Cut and the slanted plate still compare with the window. Pinned in tests/fixtures/editmath-cases.json.gz.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/editMathRust.test.ts
import { near } from "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { type BezNode } from "../src/editor/bezierCore.ts";
import { distributeDeltas, type Extent } from "../src/editor/distribute.ts";
import { flattenNow, editMathOnly, nodesForRust, pointsSummary } from "../src/editor/editMathRust.ts";
import { dimSide, pickSegment } from "../src/editor/lineDim.ts";
import { MM_TO_PIXEL as PX, createCircle, createPolyline } from "../src/shapeTransform.ts";
import { assignPartGroups } from "../src/editor/parts.ts";
import { applyPartGroups, partSummary } from "../src/editor/editMathRust.ts";
import { setSegmentLength } from "./camParts.ts";

const file = new URL("./fixtures/editmath-cases.json.gz", import.meta.url);
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v));
const N = (x: number, y: number, hi?: [number, number], ho?: [number, number], smooth = false): BezNode =>
  ({ x: x * PX, y: y * PX, ...(hi ? { hi: { x: hi[0] * PX, y: hi[1] * PX } } : {}), ...(ho ? { ho: { x: ho[0] * PX, y: ho[1] * PX } } : {}), ...(smooth ? { smooth } : {}) });

test("bezier and distribute: pinned result for Rust (editmath-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  const fl = (name: string, nodes: BezNode[], closed: boolean) => add("flatten: " + name, { op: "flatten", nodes: nodesForRust(nodes), closed }, pointsSummary(flattenNow(nodes, closed)));
  fl("straight corners, open", [N(0, 0), N(40, 0), N(40, 20)], false);
  fl("straight corners, closed", [N(0, 0), N(40, 0), N(40, 20), N(0, 20)], true);
  fl("one round node", [N(0, 0, undefined, [10, 0]), N(30, 20, [30, 10])], false);
  const k = 0.5523 * 25;
  fl("circle from four nodes", [N(25, 0, [25, -k], [25, k], true), N(0, 25, [k, 25], [-k, 25], true), N(-25, 0, [-25, k], [-25, -k], true), N(0, -25, [-k, -25], [k, -25], true)], true);
  fl("mixed corners and curves", [N(0, 0), N(20, 0, undefined, [30, 0]), N(40, 20, [40, 10]), N(20, 40), N(0, 30, [10, 40], [-10, 20])], true);
  fl("tiny curve (fewest steps)", [N(0, 0, undefined, [0.01, 0.01]), N(0.02, 0, [0.015, 0.01])], false);
  fl("huge curve (most steps)", [N(0, 0, undefined, [0, 3000]), N(4000, 0, [4000, 3000])], false);
  fl("handle on the node", [N(0, 0, undefined, [0, 0]), N(10, 10)], false);
  fl("single node", [N(5, 5)], false);
  fl("single node closed", [N(5, 5, [6, 6], [4, 4])], true);
  fl("two nodes closed", [N(0, 0, [0, -5], [0, 5]), N(10, 0, [10, 5], [10, -5])], true);

  const di = (name: string, items: Extent[]) => add("distribute: " + name, { op: "distribute", items }, distributeDeltas(items));
  di("three of different width", [{ min: 0, max: 10 }, { min: 12, max: 40 }, { min: 90, max: 100 }]);
  di("unsorted", [{ min: 90, max: 100 }, { min: 0, max: 10 }, { min: 30, max: 35 }, { min: 50, max: 70 }]);
  di("same start, different end", [{ min: 0, max: 30 }, { min: 0, max: 10 }, { min: 40, max: 45 }, { min: 70, max: 75 }]);
  di("a long one reaches furthest", [{ min: 0, max: 10 }, { min: 5, max: 200 }, { min: 50, max: 60 }, { min: 120, max: 130 }]);
  di("overlapping (negative gap)", [{ min: 0, max: 50 }, { min: 10, max: 60 }, { min: 20, max: 70 }]);
  di("all the same", [{ min: 5, max: 10 }, { min: 5, max: 10 }, { min: 5, max: 10 }]);
  di("only two", [{ min: 0, max: 1 }, { min: 5, max: 6 }]);
  di("two reach equally far", [{ min: 0, max: 10 }, { min: 20, max: 100 }, { min: 30, max: 100 }, { min: 50, max: 60 }]);
  di("odd numbers", [{ min: 3.3, max: 7.71 }, { min: 19.07, max: 22.2 }, { min: -4.4, max: -1.9 }, { min: 33.33, max: 44.44 }, { min: 10.1, max: 10.2 }]);

  type XY = { x: number; y: number };
  const Q = (x: number, y: number): XY => ({ x: x * PX, y: y * PX });
  const probe = [Q(0, 0), Q(100, 50), Q(-20, 300)];
  const pc = (name: string, a: [XY, XY], b1: XY, b2: XY) => add("printCut: " + name, { op: "printCut", marks: a, b1, b2, unitsPerMm: PX, probe }, editMathOnly({ op: "printCut", marks: a, b1, b2, unitsPerMm: PX, probe }));
  pc("straight", [Q(20, 20), Q(180, 20)], Q(25, 22), Q(185, 22));
  pc("turned a bit", [Q(20, 20), Q(180, 120)], Q(24, 18), Q(181.5, 124.2));
  pc("marks picked right to left", [Q(180, 20), Q(20, 20)], Q(25, 22), Q(185, 22));
  pc("same column, top first", [Q(50, 150), Q(50, 10)], Q(52, 9), Q(51, 149));
  pc("turned past 180°", [Q(20, 20), Q(180, 20)], Q(185, 22), Q(25, 21));
  pc("length off", [Q(20, 20), Q(180, 20)], Q(25, 22), Q(195, 22));
  pc("marks too close", [Q(20, 20), Q(25, 20)], Q(25, 22), Q(30, 22));
  const pl = (name: string, c: XY, e: XY) => add("plate: " + name, { op: "plate", c, e, unitsPerMm: PX, probe }, editMathOnly({ op: "plate", c, e, unitsPerMm: PX, probe }));
  pl("straight plate", Q(5, 5), Q(300, 5));
  pl("plate turned 3°", Q(12.5, 7.25), Q(12.5 + 250 * Math.cos(0.05), 7.25 + 250 * Math.sin(0.05)));
  pl("plate turned too much", Q(0, 0), Q(100, 50));
  pl("points too close", Q(0, 0), Q(4, 0.1));
  pl("edge to the left", Q(200, 10), Q(20, 12));

  const ld = (name: string, pts: XY[], closed: boolean, at: XY, newLen: number) => {
    const seg = pickSegment(pts, closed, at);
    add("lineDim pick: " + name, { op: "lineDimPick", pts, closed, at }, { seg, side: dimSide(pts, closed) });
    if (seg) add("lineDim set: " + name, { op: "lineDimSet", pts, closed, i: seg.i, j: seg.j, moves: seg.moves, length: newLen }, pointsSummary(setSegmentLength(pts, closed, seg, newLen)));
  };
  const box = [Q(0, 0), Q(40, 0), Q(40, 20), Q(0, 20)];
  ld("rect bottom, near the right end", box, true, Q(35, -1), 60 * PX);
  ld("rect left, near the top", box, true, Q(-1, 18), 30 * PX);
  ld("rect drawn clockwise", [...box].reverse(), true, Q(10, 21), 55 * PX);
  ld("rect with a point on an edge", [Q(0, 0), Q(20, 0), Q(40, 0), Q(40, 20), Q(0, 20)], true, Q(30, 0.5), 50 * PX);
  ld("rect across the seam", [Q(20, 0), Q(40, 0), Q(40, 20), Q(0, 20), Q(0, 0)], true, Q(5, -0.5), 70 * PX);
  ld("open line, end moves", [Q(0, 0), Q(30, 0), Q(30, 10), Q(50, 10)], false, Q(28, 1), 45 * PX);
  ld("open line, start moves", [Q(0, 0), Q(30, 0), Q(30, 10), Q(50, 10)], false, Q(2, -1), 10 * PX);
  ld("open straight line with points", [Q(0, 0), Q(10, 0), Q(20, 0), Q(35, 0)], false, Q(33, 0), 20 * PX);
  ld("nearly straight bend", [Q(0, 0), Q(20, 0), Q(40, 0.01), Q(40, 30)], false, Q(1, 0), 30 * PX);
  ld("zero length piece", [Q(5, 5), Q(5, 5)], false, Q(5, 5), 10 * PX);
  ld("all points on one line, closed", [Q(0, 0), Q(10, 0), Q(20, 0)], true, Q(5, 0), 30 * PX);
  ld("shorter", box, true, Q(39, 10), 5 * PX);

  let id = 0;
  const poly = (l: [number, number][], closed = true, more: Record<string, unknown> = {}) => ({ ...createPolyline(l.map(([x, y]) => Q(x, y)), closed, closed ? "outside" : "on-line", more), id: "s" + ++id });
  const circ = (x: number, y: number, r: number, more: Record<string, unknown> = {}) => ({ ...createCircle(x * PX, y * PX, r * PX, "inside"), ...more, id: "s" + ++id });
  const pg = (name: string, list: any[]) => {
    const before = list.map(s => s.groupId), job = { op: "partGroups", shapes: JSON.parse(JSON.stringify(list)) };
    const parts = assignPartGroups(list);
    add("partGroups: " + name, job, { groups: partSummary(before, list.map(s => s.groupId)), parts });
  };
  const plate = (x: number, y: number) => poly([[x, y], [x + 100, y], [x + 100, y + 60], [x, y + 60]]);
  pg("plate with holes", [plate(0, 0), circ(20, 20, 5), circ(70, 30, 8), poly([[40, 40], [50, 40], [50, 50], [40, 50]])]);
  pg("two plates side by side", [plate(0, 0), plate(120, 0), circ(20, 20, 5), circ(140, 20, 5)]);
  pg("island in a hole", [plate(0, 0), poly([[10, 10], [90, 10], [90, 50], [10, 50]]), poly([[30, 20], [60, 20], [60, 40], [30, 40]]), circ(45, 30, 3)]);
  pg("engraving on a plate and a loose line", [plate(0, 0), poly([[10, 10], [50, 30]], false), poly([[200, 10], [250, 30]], false, { groupId: "old" }), poly([[300, 10], [310, 30]], false)]);
  pg("text stays as it is", [plate(0, 0), poly([[10, 10], [20, 10], [20, 20]], true, { textData: { text: "A" }, groupId: "text-1" }), poly([[30, 10], [40, 10], [40, 20]], true, { isText: true })]);
  pg("only a point and a two-point loop", [poly([[5, 5], [5, 5]], false), poly([[0, 0], [10, 0]], true)]);
  pg("same size twice", [poly([[0, 0], [10, 0], [10, 10], [0, 10]]), poly([[0, 0], [10, 0], [10, 10], [0, 10]]), poly([[20, 0], [30, 0], [30, 10], [20, 10]])]);
  pg("nothing", []);

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});

// In the app the parts come from Rust's answer (applyPartGroups); taken over from the window's answer they must be the same
// parts assignPartGroups makes: same shapes together, old groups kept or removed the same way.
test("part groups: taking over the answer gives the parts assignPartGroups made", () => {
  const Q = (x: number, y: number) => ({ x: x * PX, y: y * PX });
  let id = 0;
  const poly = (l: [number, number][], closed = true, more: Record<string, unknown> = {}) => ({ ...createPolyline(l.map(([x, y]) => Q(x, y)), closed, closed ? "outside" : "on-line", more), id: "p" + ++id });
  const circ = (x: number, y: number, r: number) => ({ ...createCircle(x * PX, y * PX, r * PX, "inside"), id: "p" + ++id });
  const plate = (x: number, y: number) => poly([[x, y], [x + 100, y], [x + 100, y + 60], [x, y + 60]]);
  const sets: [string, any[]][] = [
    ["plate with holes", [plate(0, 0), circ(20, 20, 5), circ(70, 30, 8)]],
    ["two plates", [plate(0, 0), plate(120, 0), circ(20, 20, 5), circ(140, 20, 5)]],
    ["island in a hole", [plate(0, 0), poly([[10, 10], [90, 10], [90, 50], [10, 50]]), poly([[30, 20], [60, 20], [60, 40], [30, 40]]), circ(45, 30, 3)]],
    ["loose lines and an old group", [plate(0, 0), poly([[10, 10], [50, 30]], false), poly([[200, 10], [250, 30]], false, { groupId: "old" }), poly([[300, 10], [310, 30]], false)]],
  ];
  const partition = (l: any[]) => { const m = new Map<string, number>(); return l.map(x => x.groupId === undefined ? -1 : x.groupId === "old" ? "old" : (m.has(x.groupId) ? m.get(x.groupId) : (m.set(x.groupId, m.size), m.size - 1))); };
  for (const [name, list] of sets) {
    const a = structuredClone(list), b = structuredClone(list);
    const before = a.map(x => x.groupId);
    const parts = assignPartGroups(a);
    const r = JSON.parse(JSON.stringify({ groups: partSummary(before, a.map(x => x.groupId)), parts }));
    applyPartGroups(b, r);
    assert.equal(r.parts, parts, name);
    assert.deepEqual(partition(b), partition(a), name + ": parts");
    assert.deepEqual(b.map(x => x.groupId === undefined), a.map(x => x.groupId === undefined), name + ": without group");
  }
});
