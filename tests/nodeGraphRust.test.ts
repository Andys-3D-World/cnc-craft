// Node graph: TypeScript (src/nodes/graph.ts, nodeDefs.ts, moreNodes.ts) and Rust (src-tauri/src/nodegraph.rs) must give the
// same result for every node Rust works out itself (RUST_NODES in src/nodes/nodeRust.ts). Nodes Rust does not do yet go in as
// the finished TypeScript result. This test pins the TypeScript answers in tests/fixtures/nodegraph-cases.json.gz;
// `cargo test same_node_results` runs the same graphs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/nodeGraphRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Die Knoten laufen hier wie unter Vite (Pfade ohne Endung, JSON ohne Attribut) – wie in nodeGraph.test.ts
registerHooks({
  resolve(spec, ctx, next) {
    if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
      const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
      if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
    if (url.endsWith(".ts") && url.includes("/src/")) return {
      format: "module", shortCircuit: true,
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText
    };
    return next(url, ctx);
  }
});

const store = new Map<string, string>();
const G = globalThis as any;
G.localStorage ??= { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
G.window ??= { dispatchEvent() {}, addEventListener() {}, cncState: { shapes: [] } };
G.window.cncState ??= { shapes: [] };
G.CustomEvent ??= class { type: string; constructor(type: string) { this.type = type; } };
G.Event ??= class { type: string; constructor(type: string) { this.type = type; } };

const gr = await import("../src/nodes/graph.ts");
const { registerAllNodes } = await import("../src/nodes/nodeDefs.ts");
const { nodeGraphJob, nodeGraphSummary, RUST_NODES } = await import("../src/nodes/nodeRust.ts");
const { getLayers } = await import("../src/laserLayers.ts");
const { createPolyline, createCircle, MM_TO_PIXEL: PX } = await import("../src/shapeTransform.ts");
registerAllNodes();
// Knoten, der immer scheitert: was dahinter hängt, bekommt leere Eingänge
gr.registerNode({ type: "nullTest", cat: "shape", icon: "?", inputs: [], outputs: [{ name: "shapes", type: "shapes" }], params: [], run: () => ({ shapes: null }) });
gr.registerNode({ type: "boomTest", cat: "shape", icon: "!", inputs: [], outputs: [{ name: "shapes", type: "shapes" }], params: [], run: () => { throw new Error("boom"); } });

const file = new URL("./fixtures/nodegraph-cases.json.gz", import.meta.url);
const layers = getLayers().map((l: any) => l.id);

let n = 0;
const P = (l: [number, number][]) => l.map(([x, y]) => ({ x: x * PX, y: y * PX }));
const poly = (l: [number, number][], closed = true, extra: Record<string, any> = {}) => ({ ...createPolyline(P(l), closed, closed ? "outside" : "on-line", extra), id: "s" + ++n });
const rect = (x0: number, y0: number, x1: number, y1: number, extra: Record<string, any> = {}) => poly([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], true, extra);
const circle = (x: number, y: number, r: number, extra: Record<string, any> = {}) => ({ ...createCircle(x * PX, y * PX, r * PX, "outside"), id: "s" + ++n, ...extra });
const wave = (k: number) => poly(Array.from({ length: k }, (_, i) => [i * 2, 10 + 6 * Math.sin(i / 3)] as [number, number]), false);

type Spec = [id: string, type: string, params?: Record<string, any>];
type Link = [from: string, out: string, to: string, inp: string];
function graph(specs: Spec[], links: Link[], raw = false) {
  const g: any = { nodes: [], links: [] };
  for (const [id, type, params] of specs) {
    const nd = gr.createNode(type, 0, 0);
    assert.ok(nd, type);
    g.nodes.push({ ...nd, id, params: { ...nd!.params, ...(params || {}) } });
  }
  for (const [from, out, to, inp] of links) {
    if (raw) g.links.push({ from, out, to, inp });
    else assert.ok(gr.connect(g, from, out, to, inp), `${from}.${out} → ${to}.${inp}`);
  }
  return g;
}
const src = (shapes: any[]) => ({ live: false, shapes });

test("node graph: pinned result for Rust (nodegraph-cases.json.gz)", async () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = async (name: string, g: any) => {
    const res = await gr.evaluate(g, new Map());
    cases.push({ name, job: nodeGraphJob(g, res, layers), want: nodeGraphSummary(g, res) });
  };
  const one = (name: string, type: string, params: Record<string, any> = {}, input?: any[], inp = "shapes") =>
    add(name, graph(input ? [["s", "source", src(input)], ["x", type, params]] : [["x", type, params]], input ? [["s", "shapes", "x", inp]] : []));

  // ---- Quellen ----
  await one("rect default", "rect");
  await one("rect round", "rect", { w: 40, h: 20, r: 4 });
  await one("rect radius too big, tiny", "rect", { w: 0, h: -5, r: 900 });
  await one("rect infinite text", "rect", { w: "Infinity", h: "-Infinity", r: "1e999" });
  await one("rect from text values", "rect", { w: "30", h: " 12 ", r: "x" });
  await one("circle", "circle", { d: 33 });
  await one("circle zero", "circle", { d: 0 });
  await one("polygon 3", "polygon", { sides: 3, d: 20 });
  await one("polygon 7.5 rounds", "polygon", { sides: 7.5, d: 40 });
  await one("polygon many", "polygon", { sides: 200, d: 40 });
  await one("polygon sides missing", "polygon", { sides: null, d: 40 });
  await one("star", "star");
  await one("star 3 sharp", "star", { points: 3, inner: 5, d: 30 });
  await one("star inner 100, many", "star", { points: 90, inner: 120, d: 10 });

  // ---- Zahlen ----
  for (const op of ["add", "sub", "mul", "div", "min", "max", "pow"]) await one("math " + op, "math", { a: 7, op, b: 3 });
  await one("math divide by zero", "math", { a: 7, op: "div", b: 0 });
  await one("number text", "number", { value: "12.5" });
  await one("number nonsense", "number", { value: "abc" });
  await add("number into rect ports", graph([["w", "number", { value: 55 }], ["h", "math", { a: 10, op: "mul", b: 2 }], ["r", "rect", { w: 1, h: 1 }]],
    [["w", "value", "r", "w"], ["h", "value", "r", "h"]]));
  await add("math chain into star", graph([["a", "number", { value: 4 }], ["b", "math", { a: 1, op: "add", b: 2 }], ["c", "math", { op: "mul" }], ["st", "star", {}]],
    [["a", "value", "c", "a"], ["b", "value", "c", "b"], ["c", "value", "st", "points"]]));
  await add("infinite number is not used", graph([["a", "math", { a: 1e308, op: "mul", b: 1e10 }], ["r", "rect", { w: 20, h: 10 }]], [["a", "value", "r", "w"]]));
  await add("measure into circle", graph([["s", "source", src([rect(0, 0, 30, 12)])], ["m", "measure"], ["c", "circle"]],
    [["s", "shapes", "m", "shapes"], ["m", "width", "c", "d"]]));
  await one("measure nothing", "measure", {}, []);

  // ---- Formen bearbeiten ----
  const two = () => [rect(0, 0, 20, 10), circle(40, 5, 5)];
  await one("transform move", "transform", { dx: 12, dy: -3 }, two());
  await one("transform turn and scale", "transform", { angle: 30, scale: 50 }, two());
  await one("transform mirror h", "transform", { mirror: "h", dx: 1 }, [poly([[0, 0], [30, 0], [0, 10]])]);
  await one("transform mirror v, scale tiny", "transform", { mirror: "v", scale: 0 }, [poly([[0, 0], [30, 0], [0, 10]])]);
  await one("transform nothing", "transform", { dx: 5 }, []);
  await one("place corner", "place", { x: 50, y: 20 }, two());
  await one("place centre", "place", { x: 0, y: 0, anchor: "c" }, two());
  const nested = () => [rect(0, 0, 60, 40), rect(10, 10, 30, 30), rect(15, 15, 25, 25), circle(45, 20, 6)];
  await one("offset out", "offset", { dist: 2 }, nested());
  await one("offset in", "offset", { dist: 1.5, dir: "in" }, nested());
  await one("offset both, keep", "offset", { dist: 1, dir: "both", keep: true }, nested());
  await one("offset too far in", "offset", { dist: 30, dir: "in" }, [rect(0, 0, 20, 20)]);
  await one("offset only open lines", "offset", { dist: 2 }, [wave(10)]);
  await one("offset nothing", "offset", { dist: 2 }, []);
  await one("fillet", "fillet", { r: 3 }, [rect(0, 0, 40, 20), poly([[0, 30], [20, 30], [10, 50]])]);
  await one("chamfer", "fillet", { r: 2, chamfer: true }, [rect(0, 0, 40, 20), circle(60, 10, 8)]);
  await one("array", "array", { cols: 3, rows: 2, gapX: 2, gapY: 4 }, two());
  await one("array one", "array", { cols: 0, rows: 1.4 }, two());
  await one("array too many", "array", { cols: 100, rows: 100 }, [rect(0, 0, 1, 1), rect(2, 0, 3, 1), rect(4, 0, 5, 1)]);
  await one("array nothing", "array", {}, []);
  await add("merge with groups", graph([["a", "source", src([rect(0, 0, 10, 10, { groupId: "g1" }), rect(20, 0, 30, 10, { groupId: "g1" })])],
    ["b", "source", src([circle(5, 30, 4, { groupId: "g1" }), circle(25, 30, 4)])], ["c", "rect", { w: 5, h: 5 }], ["m", "merge"]],
    [["a", "shapes", "m", "a"], ["b", "shapes", "m", "b"], ["c", "shapes", "m", "c"]]));
  await add("merge one input", graph([["a", "circle"], ["m", "merge"]], [["a", "shapes", "m", "b"]]));
  await one("layer all", "layer", { laser: layers[0] ?? "", mode: "pocket", depth: 3.5 }, two());
  await one("layer unknown laser layer", "layer", { laser: "nope", mode: "", depth: 0 }, two());
  await one("layer depth negative", "layer", { depth: -2 }, two());
  await one("polar turn", "polar", { count: 6, radius: 30 }, [rect(0, 0, 10, 4)]);
  await one("polar move only, half", "polar", { count: 5, radius: 20, total: 180, turn: false }, two());
  await one("polar around itself", "polar", { count: 4, radius: 0, total: -720 }, [poly([[0, 0], [20, 0], [0, 5]])]);
  await one("polar one", "polar", { count: 0 }, [rect(0, 0, 10, 4)]);
  await one("polar too many", "polar", { count: 360 }, Array.from({ length: 60 }, (_, i) => rect(i * 2, 0, i * 2 + 1, 1)));
  await add("on path", graph([["s", "source", src([rect(0, 0, 4, 2)])], ["p", "source", src([wave(30)])], ["o", "onPath", { count: 7 }]],
    [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await add("on closed path, keep it, no turn", graph([["s", "source", src([circle(0, 0, 1)])], ["p", "source", src([circle(50, 50, 20), rect(0, 0, 30, 10)])],
    ["o", "onPath", { count: 5, turn: false, keepPath: true }]], [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await add("on path without path", graph([["s", "source", src([rect(0, 0, 4, 2)])], ["o", "onPath"]], [["s", "shapes", "o", "shapes"]]));
  await add("on path too many", graph([["s", "source", src(Array.from({ length: 30 }, (_, i) => rect(i, 0, i + 0.5, 1)))], ["p", "source", src([wave(30)])],
    ["o", "onPath", { count: 1000 }]], [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await add("on path too many with two paths", graph([["s", "source", src(Array.from({ length: 30 }, (_, i) => rect(i, 0, i + 0.5, 1)))], ["p", "source", src([wave(30), wave(20)])],
    ["o", "onPath", { count: 500 }]], [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await one("perforate", "perforate", { cut: 4, bridge: 1 }, [rect(0, 0, 40, 20, { laserLayerId: "L1", toolId: "t3", millingDepth: -1 }), circle(60, 10, 8), wave(20)]);
  await one("perforate tiny parts", "perforate", { cut: 0, bridge: 0 }, [rect(0, 0, 3, 3)]);
  await one("perforate too many", "perforate", { cut: 0.1, bridge: 0.05 }, [rect(0, 0, 1000, 1000)]);
  await one("simplify", "simplify", { tolerance: 0.5 }, [wave(60), poly(Array.from({ length: 40 }, (_, i) => [20 * Math.cos(i / 6.4), 20 * Math.sin(i / 6.4)] as [number, number])), circle(5, 5, 3)]);
  await one("simplify tolerance limits", "simplify", { tolerance: 99 }, [wave(30)]);
  await one("frame", "frame", {}, two());
  await one("frame oval, nothing inside", "frame", { frameShape: "oval", keepIn: false, margin: 3 }, two());
  await one("frame round corners too big", "frame", { r: 99, margin: 1 }, [rect(0, 0, 10, 4)]);
  await one("frame margin eats it", "frame", { margin: -20 }, [rect(0, 0, 10, 4)]);
  await one("frame nothing", "frame", {}, []);
  await one("frame keepIn 0", "frame", { keepIn: 0 }, two());
  const mixed = () => [rect(0, 0, 5, 5), rect(0, 0, 50, 30), wave(10), circle(30, 30, 15), poly([[0, 0], [2, 0], [2, 1]], false)];
  await one("filter closed", "filter", { pick: "closed" }, mixed());
  await one("filter open", "filter", { pick: "open" }, mixed());
  await one("filter size window", "filter", { pick: "all", minSize: 10, maxSize: 40 }, mixed());
  await one("filter nothing left", "filter", { pick: "all", minSize: 500 }, mixed());
  await one("filter pick missing", "filter", { pick: null }, mixed());

  // ---- Mit Knoten, die Rust noch nicht rechnet (das Fenster liefert ihr Ergebnis mit) ----
  await add("boolean then offset and output", graph([["a", "rect", { w: 40, h: 20 }], ["b", "circle", { d: 30 }], ["u", "boolean", { op: "union" }],
    ["o", "offset", { dist: 2 }], ["out", "output"]], [["a", "shapes", "u", "a"], ["b", "shapes", "u", "b"], ["u", "shapes", "o", "shapes"], ["o", "shapes", "out", "shapes"]]));
  await add("tiles then layer (beds pass through)", graph([["s", "source", src([rect(0, 0, 500, 200), circle(450, 100, 30)])], ["t", "tiles", { w: 300, h: 300 }],
    ["l", "layer", { mode: "inside" }]], [["s", "shapes", "t", "shapes"], ["t", "shapes", "l", "shapes"]]));
  await add("gear then fillet and polar", graph([["g", "gear", { teeth: 12, module: 2, bore: 5 }], ["f", "fillet", { r: 0.3 }], ["p", "polar", { count: 3, radius: 40 }]],
    [["g", "shapes", "f", "shapes"], ["f", "shapes", "p", "shapes"]]));
  await add("pattern then filter", graph([["a", "rect", { w: 60, h: 40 }], ["m", "circle", { d: 6 }], ["pt", "pattern", { gapX: 3, gapY: 3, clip: true }], ["f", "filter", { pick: "closed", minSize: 5 }]],
    [["a", "shapes", "pt", "area"], ["m", "shapes", "pt", "motif"], ["pt", "shapes", "f", "shapes"]]));
  await add("node without a list gives empty input", graph([["z", "nullTest"], ["x", "transform", { dx: 3 }]], [["z", "shapes", "x", "shapes"]]));
  await add("failing node gives empty input", graph([["b", "boomTest"], ["x", "transform", { dx: 3 }], ["m", "measure"]],
    [["b", "shapes", "x", "shapes"], ["b", "shapes", "m", "shapes"]]));

  // ---- Leitungen, die es im Editor so nicht gibt (Datei von außen) ----
  await add("loop in the links", graph([["a", "transform", { dx: 1 }], ["b", "transform", { dy: 1 }], ["c", "rect"]],
    [["a", "shapes", "b", "shapes"], ["b", "shapes", "a", "shapes"], ["c", "shapes", "a", "shapes"]], true));
  await add("links to missing nodes and ports", graph([["a", "rect"], ["b", "offset", { dist: 1 }]],
    [["ghost", "shapes", "b", "shapes"], ["a", "shapes", "b", "shapes"], ["a", "nothing", "b", "dist"], ["a", "shapes", "zzz", "shapes"]], true));
  await add("number link into a shapes input", graph([["v", "number", { value: 3 }], ["b", "fillet"]], [["v", "value", "b", "shapes"]], true));
  await add("shapes link into a number port", graph([["a", "rect"], ["b", "rect", { w: 15 }]], [["a", "shapes", "b", "w"]], true));
  await add("order follows links, not the list", graph([["d", "array", { cols: 2 }], ["c", "fillet", { r: 1 }], ["b", "place", { x: 5 }], ["a", "rect"]],
    [["a", "shapes", "b", "shapes"], ["b", "shapes", "c", "shapes"], ["c", "shapes", "d", "shapes"]]));

  assert.ok(cases.length >= 80, "cases: " + cases.length);
  // jeder Rust-Knoten kommt mindestens einmal vor
  const seen = new Set(cases.flatMap(c => (c.job as any).nodes.map((x: any) => x.type)));
  for (const k of RUST_NODES) assert.ok(seen.has(k), "no case for " + k);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/nodeGraphRust.test.ts after a wanted change");
});
