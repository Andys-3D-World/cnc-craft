// Re-import a drawing: TypeScript (src/reimportMatch.ts) and Rust (src-tauri/src/reimport.rs) must make the same plan –
// clusters and their placement, every item (same, changed, new, gone, edited, unclear with candidates and conflicts,
// moved/size/box/depth), new shapes to choose, "different", unit factor and growth, the file shapes and keysUsed – and the
// same origin records (stampImport, cleanImp). A fixed random set of projects (with and without records, parts laid out
// several times, edited in CNC Craft) against changed files (holes moved, resized, removed, added, the whole drawing moved
// or turned, other unit, other layer, handles numbered anew). Pinned in fixtures/reimport-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test reimport
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { cleanImp, stampImport } from "../src/reimportMatch.ts";
import { planReimport, near } from "./rustGen.ts";
import { linkClones } from "../src/linkedCopies.ts";
import { createCircle, createPolyline, MM_TO_PIXEL as PX, rotateShape, scaleShape, translateShape } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/reimport-cases.json.gz", import.meta.url);
let seed = 777;
const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const R = (a: number, b: number) => +(a + rnd() * (b - a)).toFixed(2);
const pick = <T,>(a: T[]) => a[Math.floor(rnd() * a.length)];
const clone = (v: any) => JSON.parse(JSON.stringify(v));
let idn = 0;
const nid = () => "i" + (idn++).toString(36);

interface E { k?: string; l?: string; g?: string; c?: [number, number, number]; p?: [number, number][]; open?: boolean; d?: number }
function drawing(es: E[], run: string, record: boolean): any[] {
  return es.map(e => {
    const s = e.c ? createCircle(e.c[0] * PX, e.c[1] * PX, e.c[2] * PX, "inside") : createPolyline(e.p!.map(([x, y]) => ({ x: x * PX, y: y * PX })), !e.open, e.open ? "on-line" : "outside");
    s.id = nid();
    if (e.g) s.groupId = e.g;
    s.source = "plate.dxf";
    if (e.d !== undefined) s.millingDepth = e.d;
    if (record) stampImport(s, null, { f: run, k: e.k ? [e.k] : undefined, l: e.l, d: e.d });
    return s;
  });
}
function plate(): E[] {
  const w = R(60, 140), h = R(40, 90), n = 2 + Math.floor(rnd() * 5), layer = rnd() < 0.5 ? "CUT" : undefined;
  const es: E[] = [{ g: "A", k: "10", l: layer, p: [[0, 0], [w, 0], [w, h], [w * 0.2, h], [0, h * 0.6]] }];
  for (let i = 0; i < n; i++) es.push({ g: "A", k: String(11 + i), l: rnd() < 0.3 ? "HOLES" : layer, c: [R(8, w - 8), R(8, h - 8), R(1.5, 4)], d: rnd() < 0.2 ? -3 : undefined });
  if (rnd() < 0.4) es.push({ g: "A", k: "30", p: [[5, 5], [w * 0.5, 5]], open: true });
  if (rnd() < 0.3) es.push({ g: "B", k: "40", p: [[w + 20, 0], [w + 50, 0], [w + 50, 25], [w + 20, 25]] });
  return es;
}
/** a changed file: holes moved, resized, removed, added, handles renumbered, layer changed, whole drawing moved */
function changed(es: E[]): E[] {
  const out = clone(es) as E[];
  const what = Math.floor(rnd() * 9);
  const holes = out.filter(e => e.c);
  if (what === 0 && holes.length) { const h = pick(holes); h.c = [h.c![0] + R(-6, 6), h.c![1] + R(-6, 6), h.c![2]]; }
  else if (what === 1 && holes.length) { const h = pick(holes); h.c = [h.c![0], h.c![1], h.c![2] * 1.5]; }
  else if (what === 2 && holes.length) out.splice(out.indexOf(pick(holes)), 1);
  else if (what === 3) out.push({ g: "A", k: "99", c: [R(10, 40), R(10, 30), 2] });
  else if (what === 4) out.forEach((e, i) => { e.k = String(500 + ((i * 7) % out.length)); });
  else if (what === 5) { const e = pick(out); e.l = "OTHER"; if (e.c) e.c = [e.c[0] + 3, e.c[1], e.c[2]]; }
  else if (what === 6) { const dx = R(-80, 80), dy = R(-80, 80); out.forEach(e => { if (e.c) e.c = [e.c[0] + dx, e.c[1] + dy, e.c[2]]; if (e.p) e.p = e.p.map(([x, y]) => [x + dx, y + dy]); }); }
  else if (what === 7) { const e = out[0]; e.p = e.p!.map(([x, y], i) => (i === 2 ? [x + 10, y + 5] : [x, y])); }
  else { const h = holes[0]; if (h) h.d = -4.5; }
  return out;
}

const plans: unknown[] = [];
function record(lists: any[][], fileShapes: any[], opt: any = {}) {
  const job = { kind: "plan", lists: lists.map(shapes => ({ shapes: clone(shapes) })), file: clone(fileShapes), source: "plate.dxf", ...opt };
  const p = planReimport(lists.map(shapes => ({ shapes: clone(shapes) })), clone(fileShapes), { source: "plate.dxf", ...opt });
  plans.push({ job, want: clone(p) });
}

test("re-import: pinned plans for Rust (reimport-cases.json.gz)", () => {
  for (let k = 0; k < 40; k++) {
    const es = plate(), rec = rnd() < 0.6, run = "r" + k;
    const base = drawing(es, run, rec);
    const gid = "part-" + k;
    base.forEach(s => { if (s.groupId) s.groupId = gid + s.groupId; });
    // laid out on the bed: moved, sometimes turned or mirrored, sometimes a second placement
    const at = (s: any, j: number) => { translateShape(s, (j * 250 + 30) * PX, 20 * PX); };
    const lists: any[][] = [[]];
    const copies = rnd() < 0.35 ? 2 : 1;
    for (let j = 0; j < copies; j++) {
      const place = clone(base).map((s: any) => { s.id = nid(); if (s.groupId) s.groupId += "/" + j; return s; });
      const how = Math.floor(rnd() * 4);
      for (const s of place) { if (how === 1) rotateShape(s, 0, 0, Math.PI / 2); if (how === 2) scaleShape(s, 0, 0, -1, 1); at(s, j); }
      lists[0].push(...place);
    }
    // edited in CNC Craft
    if (rnd() < 0.3) { const s = pick(lists[0].filter(s => s.type === "circle")); if (s) translateShape(s, 3 * PX, 0); }
    if (rnd() < 0.15) { const s = lists[0].find(s => s.type === "polyline" && s.closed); if (s) { s.points[1] = { x: s.points[1].x + 4, y: s.points[1].y }; } }
    if (rnd() < 0.2) lists.push([{ ...clone(lists[0][0]), id: nid(), x: 0 }]);   // a second list (other bed)
    if (rnd() < 0.15) { const l = clone(lists[0][0]); l.id = nid(); linkClones([lists[0][0]], [l]); translateShape(l, 0, 400); lists[0].push(l); }
    if (rnd() < 0.1) lists[0].push({ id: nid(), type: "image", source: "plate.dxf", points: [], x: 0, y: 0, w: 1, h: 1 });
    const nu = drawing(changed(es), "new" + k, true);
    record(lists, nu);
    if (k % 5 === 0) record(lists, drawing(es, "same" + k, true));                                   // same file again
    if (k % 7 === 0) record(lists, drawing(es, "u" + k, true).map(s => { scaleShape(s, 0, 0, 1 / 25.4, 1 / 25.4); stampImport(s, null, { f: s.imp.f, k: s.imp.k, l: s.imp.l }); return s; }), { unit: pick(["before", "file"]) });
    if (k % 9 === 0) record(lists, nu, { tol: 0.4 });
    if (k % 11 === 0) record(lists, drawing(es, "rot" + k, true).map(s => { rotateShape(s, 0, 0, 0.7); return s; }));
  }
  // symmetric hole patterns without an outline (old project): several placements fit equally well
  const square: E[] = [{ c: [0, 0, 3] }, { c: [40, 0, 3] }, { c: [40, 40, 3] }, { c: [0, 40, 3] }];
  for (const rec of [false, true]) {
    const l = drawing(square, "sq", rec);
    l.forEach(s => translateShape(s, 100 * PX, 50 * PX));
    record([l], drawing(square, "sq2", true));
    const moved = clone(square); moved[1].c = [43, 2, 3];
    record([l], drawing(moved, "sq3", true));
    record([l], drawing([...square, { c: [20, 20, 3] }], "sq4", true));
    record([l], drawing([{ c: [0, 0, 3] }, { c: [40, 0, 3] }], "sq5", true));
  }
  // two equal holes side by side, one of them moved half way to the other: unclear
  const pair: E[] = [{ g: "A", p: [[0, 0], [80, 0], [80, 30], [0, 30]] }, { g: "A", c: [30, 15, 3] }, { g: "A", c: [50, 15, 3] }];
  for (const rec of [false, true]) {
    const l = drawing(pair, "pp", rec);
    const ch = clone(pair); ch[1].c = [40, 15, 3]; ch[2].c = [44, 15, 3];
    record([l], drawing(ch, "pp2", true));
    const add = clone(pair); add.push({ g: "A", c: [40, 15, 3] }, { g: "A", c: [40, 25, 3] });
    record([l], drawing(add, "pp3", true));
  }
  // edited in CNC Craft and changed in the file: a conflict
  {
    const l = drawing(pair, "cf", true);
    translateShape(l[1], 2 * PX, 0);
    const ch = clone(pair); ch[1].c = [32, 18, 3];
    record([l], drawing(ch, "cf2", true));
  }
  // borderline cases
  {
    const fine = (v: number) => +v.toFixed(5);
    const es: E[] = [{ g: "A", k: "1", p: [[0, 0], [fine(80.123456), 0], [fine(80.123456), fine(40.987654)], [fine(17.33333), fine(40.987654)], [0, fine(23.45678)]] },
      { g: "A", k: "2", c: [fine(20.111111), fine(15.777777), 3] }, { g: "A", k: "3", c: [fine(60.31415), fine(25.27182), 2] },
      { g: "A", k: "4", p: [[5, 30], [15, 35], [25, 31]], open: true }];
    for (const rec of [true, false]) {
      const l = drawing(es, "fine", rec);
      l.forEach(s => { rotateShape(s, 0, 0, 0.3); translateShape(s, 50.12345, 20.6789); });
      record([l], drawing(es, "fine2", true));
      const m1 = clone(es); m1[1].c = [m1[1].c![0] + 0.3, m1[1].c![1], 3]; record([l], drawing(m1, "fine3", true));      // moved 0.3 mm
      const m2 = clone(es); m2[2].c = [m2[2].c![0], m2[2].c![1], 2.025]; record([l], drawing(m2, "fine4", true));         // radius +0.025 mm
      const m3 = clone(es); m3.forEach(e => { if (e.c) e.c = [e.c[0] + 2, e.c[1], e.c[2]]; if (e.p) e.p = e.p.map(([x, y], i) => [x + (i % 2), y]); }); record([l], drawing(m3, "fine5", true)); // everything changed
      const m4 = clone(es); m4[3].p = [[5, 30], [15, 36], [25, 31]]; record([l], drawing(m4, "fine6", true));            // open line bent
    }
    // several handles per shape, half of them shared
    const keyed = (keys: string[][]) => drawing(es, "keys", true).map((s, i) => { s.imp.k = keys[i % keys.length]; return s; });
    const l = keyed([["a", "b", "c"], ["d", "e"], ["f"], ["g", "h"]]);
    record([l], keyed([["a", "x", "y"], ["d", "e"], ["f", "z"], ["q"]]));
    record([l], keyed([["a", "b", "x"], ["d"], ["f"], ["g", "h", "i", "j"]]));
    // generator shapes and tiny shapes do not take part / are stamped with one point
    const withGen = drawing(es, "gen", true); withGen.push({ ...clone(withGen[1]), id: nid(), gen: { kind: "box" } });
    withGen.push(...drawing([{ p: [[90, 90], [90.2, 90.1], [90.1, 90.3]] }], "tiny", true));
    record([withGen], drawing(es, "gen2", true));
    // one shape alone in project and file, file in inches: no unit change from a single shape
    const one: E[] = [{ c: [10, 10, 5] }];
    record([drawing(one, "one", true)], drawing(one, "one2", true).map(s => { scaleShape(s, 0, 0, 1 / 25.4, 1 / 25.4); stampImport(s, null, { f: "u" }); return s; }));
  }
  // nothing in common, empty file, empty project
  record([drawing(plate(), "x", true)], drawing([{ p: [[0, 0], [5, 0], [5, 5]] }], "y", true));
  record([drawing(plate(), "x", false)], []);
  record([[]], drawing(plate(), "z", true));

  // origin records: stamps through a transform, and cleaning untrusted ones
  const stamps = [...drawing(plate(), "s", false), ...drawing([{ p: [[0, 0], [0.4, 0.1], [0.2, 0.3]] }, { p: [[0, 0], [0.2, 0.2], [0.4, 0.4], [3, 3]] }], "s2", false), Object.assign(createPolyline([{ x: 0, y: 0 }, { x: 0, y: 0 }], false, "on-line"), { id: "deg" }), { id: "t", type: "text", x: 1 }].map(s => {
    const c = clone(s), m = [0, 1, -1, 0, 30, 40];
    stampImport(c, m as any, { f: "run", k: ["b", "a", "b", "x".repeat(70)], l: "Ebene äö", d: -2, m: { v: "top", h: 1, p: 2 } });
    const c2 = clone(s);
    stampImport(c2, null, { f: "run2" });
    return { s, m, a: c, b: c2 };
  });
  const imps = [{ f: "a", r: [1, 2], i: [0], n: 3, len: 4, area: 5 }, { f: "a", r: [1, 2, 3, 4], i: [0, 2], n: 5, len: 1, area: 0, k: ["z", "y", "z", ""], l: 7, d: 2, m: { v: "left", h: "2", p: 1, holes: false, feat: true } },
    { f: "", r: [1, 2], i: [0], n: 1, len: 1, area: 1 }, { f: "a", r: [1], i: [0], n: 1, len: 1, area: 1 }, { f: "a", r: [1, 2], i: [0.5], n: 1, len: 1, area: 1 },
    { f: "a", r: [1, 2], i: [0], n: -1, len: 1, area: 1 }, { f: "a", r: [1, 2, 3, 4, 5, 6, 7, 8], i: [0, 1, 2, 3], n: 5, len: 1, area: 1 }, { f: "x".repeat(41), r: [1, 2], i: [0], n: 1, len: 1, area: 1 }, null, "imp", { f: "a", r: [1, 2], i: [0], n: 1, len: 1, area: 1, m: { v: "up", h: 1, p: 1 } }];
  assert.ok(plans.length >= 50);
  const text = JSON.stringify({ plans, stamps, imps: imps.map(v => ({ v, want: cleanImp(v) })) }) + "\n";
  // the plans come from Rust now (own field order): the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(text, { level: 9 }));
  else near(JSON.parse(text), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
