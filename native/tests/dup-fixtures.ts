// REFERENCE OF "DUPLICATE" (dialog without nesting and without linked copies) for the twin test of the native trial app
// (native/src/dupwin.rs). The app's steps live in src-ui/edcmd.rs (duplicate_many, make_copies, occupied_area – they run
// as WebAssembly in the browser); here the same steps run headless line for line with the app's own shape functions
// (src/shapeTransform.ts: cloneShape, translateShape, shapeToPaths, pointInPath, pathArea).
//
//   node native/tests/dup-fixtures.ts
// writes native/tests/fixtures/dup-twins.json; `cd native && cargo test --release dup` compares.
// Ids come from a counter (the app rolls dice; the test compares ids by order only), so the file is the same every run.
import { writeFileSync } from "node:fs";
import { cloneShape, translateShape, shapeToPaths, pointInPath, pathArea } from "../../src/shapeTransform.ts";
import en from "../../src/i18n/lang/en.json" with { type: "json" };

let idN = 0;
const newId = () => "n" + (++idN).toString(36).padStart(8, "0");
const m = 2;
const P = 2;
const pt = (x: number, y: number) => ({ x: x * P, y: y * P });
const poly = (id: string, pts: { x: number; y: number }[], closed: boolean, extra: Record<string, unknown> = {}) => {
  const xs = pts.map(p => p.x), ys = pts.map(p => p.y);
  const x = Math.min(...xs), y = Math.min(...ys);
  return { id, type: "polyline", points: pts, closed, x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y, rotation: 0, millingMode: "outside", millingDepth: -2, ...extra };
};
const circle = (id: string, cx: number, cy: number, r: number, extra: Record<string, unknown> = {}) =>
  ({ id, type: "circle", x: cx * P, y: cy * P, w: r * P, h: r * P, rotation: 0, millingMode: "outside", millingDepth: -2, ...extra });
const rect = (id: string, x0: number, y0: number, x1: number, y1: number, extra: Record<string, unknown> = {}) =>
  poly(id, [pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)], true, extra);

// make_copies (src-ui/edcmd.rs), not linked
function makeCopies(source: any[], offsetPx: number): any[] {
  const groupMap = new Map(), genMap = new Map();
  const out = source.map(s => {
    const c = cloneShape(s);
    c.id = newId();
    delete c.ngOut;
    delete c.from3d;
    if (c.gen) {
      if (!genMap.has(c.gen.id)) genMap.set(c.gen.id, newId());
      c.gen.id = genMap.get(c.gen.id);
    }
    if (c.groupId) {
      if (!groupMap.has(c.groupId)) groupMap.set(c.groupId, "grp-" + newId());
      c.groupId = groupMap.get(c.groupId);
    }
    translateShape(c, offsetPx, -offsetPx);
    return c;
  });
  const idMap = new Map(source.map((s, i) => [s.id, out[i].id]));
  for (const c of out) if (Array.isArray(c.islandFor)) c.islandFor = c.islandFor.map((id: any) => idMap.get(id) ?? id);
  for (const c of out) delete c.linkFrame;
  return out;
}

// occupied_area (src-ui/edcmd.rs)
function occupiedArea(sel: any[], gapPx: number): number {
  const paths = sel.flatMap(s => shapeToPaths(s));
  const closed = paths.filter(p => p.closed && p.pts.length >= 3);
  let area = 0, perim = 0;
  closed.forEach((p, i) => {
    const p0 = p.pts[0];
    const depth = closed.filter((q, j) => j !== i && pointInPath(p0.x, p0.y, q.pts)).length;
    area += (depth % 2 === 1 ? -1 : 1) * Math.abs(pathArea(p.pts));
  });
  for (const p of paths) for (let i = 1; i < p.pts.length; i++) perim += Math.hypot(p.pts[i].x - p.pts[i - 1].x, p.pts[i].y - p.pts[i - 1].y);
  return Math.max(0, area) + (perim * gapPx) / 4;
}

const tv = (k: string, v: Record<string, unknown>) => Object.entries(v).reduce((s, [a, b]) => s.replaceAll(`{${a}}`, String(b)), (en as any)[k] as string);

interface DupCase { name: string; shapes: any[]; sel: number[]; bed: [number, number]; fill: boolean; count: number; gap: number; margin: number }

// duplicate_many (src-ui/edcmd.rs) with nest = false and linked = false
function run(c: DupCase) {
  const shapes = cloneShape(c.shapes) as any[];
  const sel = c.sel.map(i => shapes[i]);
  let want = c.count;
  if (c.fill) {
    const mg = 2 * c.margin;
    const free = Math.max(0, c.bed[0] - mg) * Math.max(0, c.bed[1] - mg) * m * m;
    const one = occupiedArea(sel, c.gap * m);
    want = Math.min(999, one > 0 ? Math.floor(free / one) : 999);
  }
  const sets = [sel];
  for (let i = 1; i <= want; i++) sets.push(makeCopies(sel, 5 * m * i));
  const copies = sets.slice(1).flat();
  const after = shapes.concat(copies);
  const ids = new Set([...sel.map(s => s.id), ...copies.map(s => s.id)]);
  const selAfter = after.map((s, i) => (ids.has(s.id) ? i : -1)).filter(i => i >= 0);
  const made = want;
  const log = !made ? tv("dup.none", {}) : c.fill ? tv("dup.full", { n: made }) : tv("dup.done", { n: made });
  return { ...c, want, after, selAfter, log };
}

const CASES: DupCase[] = [
  { name: "count-3-rect", shapes: [rect("a", 10, 10, 60, 40), circle("b", 150, 100, 10)], sel: [0], bed: [300, 200], fill: false, count: 3, gap: 3, margin: 3 },
  { name: "count-2-group-gen", shapes: [
      rect("g1", 20, 20, 80, 60, { groupId: "grp-x", gen: { id: "gen1", type: "boxgen" } }),
      circle("g2", 50, 40, 8, { groupId: "grp-x", gen: { id: "gen1", type: "boxgen" }, millingMode: "inside" }),
      circle("c", 200, 150, 5)], sel: [0, 1], bed: [300, 200], fill: false, count: 2, gap: 3, margin: 3 },
  { name: "count-1-open-line", shapes: [poly("l", [pt(0, 0), pt(30, 40), pt(90, 10)], false, { millingMode: "on-line", ngOut: "x", linkFrame: [1, 0, 0, 1, 0, 0] })], sel: [0], bed: [300, 200], fill: false, count: 1, gap: 3, margin: 3 },
  { name: "fill-circle", shapes: [circle("f", 20, 20, 10)], sel: [0], bed: [300, 200], fill: true, count: 1, gap: 3, margin: 3 },
  { name: "fill-ring-with-hole", shapes: [circle("o", 30, 30, 20), circle("i", 30, 30, 12, { millingMode: "inside" })], sel: [0, 1], bed: [200, 150], fill: true, count: 1, gap: 2, margin: 5 },
  { name: "fill-rect-big-gap", shapes: [rect("r", 0, 0, 50, 30), rect("z", 100, 100, 120, 120)], sel: [0], bed: [400, 300], fill: true, count: 1, gap: 10, margin: 0 },
  { name: "fill-nothing-fits", shapes: [rect("big", 0, 0, 500, 500)], sel: [0], bed: [100, 100], fill: true, count: 1, gap: 3, margin: 3 },
];

const out = CASES.map(run);
writeFileSync(new URL("./fixtures/dup-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
console.log(`dup-twins.json: ${out.length} cases`);
