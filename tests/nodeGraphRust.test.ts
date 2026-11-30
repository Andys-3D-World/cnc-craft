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

await import("./svgFontShim.ts");
// Mandala and puzzle nodes are only calculated by Rust (WebAssembly) – npm test builds the file first
const rn = await import("../src/wasm/rustNow.ts");
const { near } = await import("./rustGen.ts");
assert.ok(await rn.loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm");
const gr = await import("../src/nodes/graph.ts");
const { registerAllNodes } = await import("../src/nodes/nodeDefs.ts");
const { firstDiff, nodeGraphJob, nodeGraphSummary, pickPlaced, placeOutput, placeOutputs, RUST_NODES } = await import("../src/nodes/nodeRust.ts");
const { loadRustNow } = await import("../src/wasm/rustNow.ts");
const { getLayers } = await import("../src/laserLayers.ts");
const { SHAPES } = await import("../src/editor/shapeLibrary.ts");
const { preloadNodeData } = await import("../src/nodes/moreNodes.ts");
await preloadNodeData();
const { createPolyline, createCircle, updatePolylineBounds, MM_TO_PIXEL: PX } = await import("../src/shapeTransform.ts");
registerAllNodes();
// Knoten, der immer scheitert: was dahinter hängt, bekommt leere Eingänge
gr.registerNode({ type: "nullTest", cat: "shape", icon: "?", inputs: [], outputs: [{ name: "shapes", type: "shapes" }], params: [], run: () => ({ shapes: null }) });
gr.registerNode({ type: "boomTest", cat: "shape", icon: "!", inputs: [], outputs: [{ name: "shapes", type: "shapes" }], params: [], run: () => { throw new Error("boom"); } });

const file = new URL("./fixtures/nodegraph-cases.json.gz", import.meta.url);
const placeFile = new URL("./fixtures/nodegraph-place.json.gz", import.meta.url);
const layers = getLayers().map((l: any) => l.id);

let n = 0;
const P = (l: [number, number][]) => l.map(([x, y]) => ({ x: x * PX, y: y * PX }));
const poly = (l: [number, number][], closed = true, extra: Record<string, any> = {}) => ({ ...createPolyline(P(l), closed, closed ? "outside" : "on-line", extra), id: "s" + ++n });
const rect = (x0: number, y0: number, x1: number, y1: number, extra: Record<string, any> = {}) => poly([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], true, extra);
const circle = (x: number, y: number, r: number, extra: Record<string, any> = {}) => ({ ...createCircle(x * PX, y * PX, r * PX, "outside"), id: "s" + ++n, ...extra });
/** kleines Bild (die Bilddaten sind nur ein Platzhalter – gerechnet wird mit den Ecken und Einstellungen) */
const image = (corners: [number, number][], img: Record<string, any> = {}) => {
  const s: any = { id: "img" + ++n, type: "image", points: P(corners), x: 0, y: 0, w: 0, h: 0, rotation: 0, millingMode: "on-line", millingDepth: -0.1,
    img: { src: "data:image/png;base64,iVBORw0KGgo=", pw: 10, ph: 8, preset: "photo", raster: { method: "jarvis", threshold: 0.5, cell: 6, angle: 0 },
      adjust: { sharpen: 35 }, interval: 0.1, minPower: 0, overscan: 2, ...img } };
  updatePolylineBounds(s);
  return s;
};
const pic = () => image([[10, 10], [60, 10], [60, 50], [10, 50]]);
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

/**
 * „Aufs Bett“ wie in nodeRust.ts `placeOutputs`: Formen je Ausgabe-Knoten mit Kennungen der Reihe nach (n0, n1 …).
 * Hat der Graph keine Ausgabe, hängt eine an den letzten Knoten mit Formen und den letzten mit Bild.
 */
async function placeCase(g: any) {
  let h = g;
  if (!g.nodes.some((x: any) => x.type === "output")) {
    const port = (t: string) => [...g.nodes].reverse().find((x: any) => gr.nodeDef(x.type)?.outputs.some((p: any) => p.name === t && p.type === t));
    const sh = port("shapes"), im = port("image");
    if (!sh && !im) return null;
    const o = gr.createNode("output", 0, 0)!;
    h = { nodes: [...g.nodes, { ...o, id: "zzOut" }], links: [...g.links] };
    if (sh) h.links.push({ from: sh.id, out: "shapes", to: "zzOut", inp: "shapes" });
    if (im) h.links.push({ from: im.id, out: "image", to: "zzOut", inp: "image" });
  }
  const res = await gr.evaluate(h, new Map());
  const ids: string[] = [];
  const placed: Record<string, unknown> = {};
  for (const n of h.nodes) {
    const r = res.get(n.id);
    if (n.type !== "output" || !r || r.error) continue;
    try { placed[n.id] = JSON.parse(JSON.stringify(placeOutput(r.out || {}, n.id, () => { const v = "n" + ids.length; ids.push(v); return v; }))); } catch { placed[n.id] = null; }
  }
  // Bilder gehen ohne Bilddaten durch Rust
  for (const p of Object.values(placed) as any[]) for (const s of p?.shapes || []) if (s?.type === "image" && s.img) s.img.src = "";
  return { job: { ...nodeGraphJob(h, res, layers, id => SHAPES.find((x: any) => x.id === id)?.d ?? null), ids }, want: { summary: nodeGraphSummary(h, res), placed } };
}

test("node graph: pinned result for Rust (nodegraph-cases.json.gz, nodegraph-place.json.gz)", async () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const places: { name: string; job: unknown; want: unknown }[] = [];
  const add = async (name: string, g: any) => {
    const res = await gr.evaluate(g, new Map());
    cases.push({ name, job: nodeGraphJob(g, res, layers, id => SHAPES.find((x: any) => x.id === id)?.d ?? null), want: nodeGraphSummary(g, res) });
    const p = await placeCase(g);
    if (p) places.push({ name, ...p });
  };
  const one = (name: string, type: string, params: Record<string, any> = {}, input?: any[], inp = "shapes") =>
    add(name, graph(input ? [["s", "source", src(input)], ["x", type, params]] : [["x", type, params]], input ? [["s", "shapes", "x", inp]] : []));

  // ---- Quellen ----
  await one("rect default", "rect");
  await one("rect round", "rect", { w: 40, h: 20, r: 4 });
  await one("rect radius too big, tiny", "rect", { w: 0, h: -5, r: 900 });
  await one("rect infinite text", "rect", { w: "Infinity", h: "-Infinity", r: "1e999" });
  await one("rect radius limited by the height", "rect", { w: 40, h: 10, r: 8 });
  await one("rect from text values", "rect", { w: "30", h: " 12 ", r: "x" });
  await one("circle", "circle", { d: 33 });
  await one("circle zero", "circle", { d: 0 });
  await one("polygon 3", "polygon", { sides: 3, d: 20 });
  await one("polygon 7.5 rounds", "polygon", { sides: 7.5, d: 40 });
  await one("polygon many", "polygon", { sides: 200, d: 40 });
  await one("polygon sides not a number", "polygon", { sides: "x", d: 40 });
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
  await one("offset two of the same size overlapping", "offset", { dist: 1 }, [rect(0, 0, 20, 20), rect(5, 5, 25, 25)]);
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
  await one("polar negative radius", "polar", { count: 3, radius: -10 }, [rect(0, 0, 10, 4)]);
  await one("polar one", "polar", { count: 0 }, [rect(0, 0, 10, 4)]);
  await one("polar too many", "polar", { count: 360 }, Array.from({ length: 60 }, (_, i) => rect(i * 2, 0, i * 2 + 1, 1)));
  await add("on path", graph([["s", "source", src([rect(0, 0, 4, 2)])], ["p", "source", src([wave(30)])], ["o", "onPath", { count: 7 }]],
    [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await add("on closed path, keep it, no turn", graph([["s", "source", src([circle(0, 0, 1)])], ["p", "source", src([circle(50, 50, 20), rect(0, 0, 30, 10)])],
    ["o", "onPath", { count: 5, turn: false, keepPath: true }]], [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await add("on a straight line of two points", graph([["s", "source", src([rect(0, 0, 4, 2)])], ["p", "source", src([poly([[0, 0], [50, 0]], false)])], ["o", "onPath", { count: 4 }]],
    [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await add("on path without path", graph([["s", "source", src([rect(0, 0, 4, 2)])], ["o", "onPath"]], [["s", "shapes", "o", "shapes"]]));
  await add("on path too many", graph([["s", "source", src(Array.from({ length: 30 }, (_, i) => rect(i, 0, i + 0.5, 1)))], ["p", "source", src([wave(30)])],
    ["o", "onPath", { count: 1000 }]], [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await add("on path too many with two paths", graph([["s", "source", src(Array.from({ length: 30 }, (_, i) => rect(i, 0, i + 0.5, 1)))], ["p", "source", src([wave(30), wave(20)])],
    ["o", "onPath", { count: 500 }]], [["s", "shapes", "o", "shapes"], ["p", "shapes", "o", "path"]]));
  await one("perforate", "perforate", { cut: 4, bridge: 1 }, [rect(0, 0, 40, 20, { laserLayerId: "L1", toolId: "t3", millingDepth: -1 }), circle(60, 10, 8), wave(20)]);
  await one("perforate tiny parts", "perforate", { cut: 0, bridge: 0 }, [rect(0, 0, 3, 3)]);
  await one("perforate too many", "perforate", { cut: 0.1, bridge: 0.05 }, [rect(0, 0, 1000, 1000)]);
  await one("simplify", "simplify", { tolerance: 0.5 }, [wave(60), poly(Array.from({ length: 40 }, (_, i) => [20 * Math.cos(i / 6.4), 20 * Math.sin(i / 6.4)] as [number, number])), circle(5, 5, 3)]);
  await one("simplify three points", "simplify", { tolerance: 0.5 }, [poly([[0, 0], [10, 0.01], [20, 0]], false), poly([[0, 10], [10, 10.01], [20, 10]], true)]);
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

  // ---- Generatoren ----
  await one("mandala", "mandala", { d: 80, sym: 8, rings: 2, seed: 3 });
  for (const [edge, center, motif] of [["round", "hole", "petal"], ["wavy", "none", "drop"], ["zigzag", "star", "fan"], ["lace", "dots", "onion"], ["bogus", "bogus", "bogus"]]) {
    await one(`mandala ${edge} ${center} ${motif}`, "mandala", { d: 60, sym: 6, rings: 1, edge, center, motif, web: 0 });
  }
  await one("mandala seed text, tiny", "mandala", { d: 5, sym: "10", seed: "2.6", rings: 9 });
  await one("mandala seed with a fraction", "mandala", { d: 80, sym: 8, rings: 2, seed: 2.6 });
  await one("puzzle", "puzzle", { w: 60, h: 40, cols: 3, rows: 2 });
  for (const outline of ["rounded", "oval", "heart", "bogus"]) await one("puzzle " + outline, "puzzle", { w: 50, h: 50, cols: 2, rows: 2, outline, seed: 4 });
  await one("puzzle one piece, limits", "puzzle", { w: 1, h: 999, cols: 0.4, rows: 99, seed: 0 });
  await one("vent", "vent", { w: 60, h: 40, hole: 5 });
  for (const holePattern of ["round", "square", "slot", "bogus"]) await one("vent " + holePattern, "vent", { w: 50, h: 30, holePattern, hole: 4, plate: false });
  await one("vent hole too big", "vent", { w: 20, h: 20, hole: 30, margin: 0 });
  await one("vent too many holes", "vent", { w: 160, h: 160, hole: 0.5, web: 0.3, margin: 0 });
  await one("hinge", "hinge", { w: 80, h: 40, zone: 30 });
  for (const cuts of ["wave", "slots", "bogus"]) await one("hinge " + cuts, "hinge", { w: 60, h: 30, zone: 20, cuts, plate: false, thick: 1 });
  await one("hinge zone wider than the panel", "hinge", { w: 20, h: 20, zone: 90, thick: 6 });
  await one("hinge very thin", "hinge", { w: 40, h: 30, zone: 20, thick: 0.1 });
  await one("hinge too many lines", "hinge", { w: 5000, h: 100, zone: 5000, thick: 0.5 });

  // ---- Verbinden / Abziehen ----
  const lapping = () => [rect(0, 0, 30, 20, { toolId: "t1", laserLayerId: "L2" }), circle(30, 10, 8), rect(50, 0, 60, 10)];
  await one("boolean union in one input", "boolean", { op: "union" }, lapping(), "a");
  await one("boolean union of a single part", "boolean", { op: "union" }, [rect(0, 0, 10, 10)], "a");
  await one("boolean union, only open lines", "boolean", { op: "union" }, [wave(10), wave(5)], "a");
  await one("boolean union of a group with a hole", "boolean", { op: "union" }, [rect(0, 0, 40, 40, { groupId: "g" }), rect(10, 10, 30, 30, { groupId: "g" }), rect(35, 35, 60, 60)], "a");
  const ab = (name: string, op: string, A: any[], B: any[]) => add("boolean " + name, graph([["a", "source", src(A)], ["b", "source", src(B)], ["x", "boolean", { op }]],
    [["a", "shapes", "x", "a"], ["b", "shapes", "x", "b"]]));
  await ab("subtract", "subtract", [rect(0, 0, 40, 30, { millingDepth: -6 })], [circle(20, 15, 6), rect(35, 0, 45, 10)]);
  await ab("subtract makes a hole", "subtract", [rect(0, 0, 40, 30)], [rect(10, 10, 20, 20)]);
  await ab("subtract everything", "subtract", [rect(0, 0, 10, 10)], [rect(-5, -5, 20, 20)]);
  await ab("intersect", "intersect", [rect(0, 0, 30, 30), rect(40, 0, 50, 10)], [circle(30, 15, 12)]);
  await ab("intersect no overlap", "intersect", [rect(0, 0, 10, 10)], [rect(20, 20, 30, 30)]);
  await ab("xor", "xor", [rect(0, 0, 20, 20)], [rect(10, 10, 30, 30)]);
  await ab("union of both inputs", "union", [rect(0, 0, 20, 20)], [rect(10, 10, 30, 30), circle(40, 40, 5)]);
  await ab("other operation name", "bogus", [rect(0, 0, 20, 20)], [rect(10, 10, 30, 30)]);
  await ab("second input only lines", "subtract", [rect(0, 0, 20, 20)], [wave(8)]);
  await ab("first input empty", "subtract", [], [rect(0, 0, 20, 20)]);
  await add("boolean after array and before offset", graph([["r", "rect", { w: 10, h: 10 }], ["a", "array", { cols: 3, rows: 1, gapX: -2 }], ["u", "boolean", { op: "union" }],
    ["o", "offset", { dist: 1 }]], [["r", "shapes", "a", "shapes"], ["a", "shapes", "u", "a"], ["u", "shapes", "o", "shapes"]]));

  // ---- Kacheln ----
  const big = () => [rect(0, 0, 250, 120, { toolId: "t2", millingDepth: -4 }), rect(20, 20, 60, 60, { groupId: "h" }), circle(40, 40, 8, { groupId: "h" }),
    poly([[0, 130], [240, 140]], false, { millingMode: "inside" }), circle(200, 60, 30), rect(150, 10, 160, 20)];
  await one("tiles on beds", "tiles", { w: 100, h: 100 }, big());
  await one("tiles without beds", "tiles", { w: 120, h: 80, toBeds: false }, big());
  await one("tiles bigger than everything", "tiles", { w: 1000, h: 1000 }, big());
  await one("tiles too many", "tiles", { w: 1, h: 1 }, big());
  await one("tiles size missing", "tiles", { w: null, h: "x" }, [rect(0, 0, 3, 3)]);
  await one("tiles nothing", "tiles", {}, []);
  await one("tiles with an empty tile between", "tiles", { w: 100, h: 100 }, [rect(0, 0, 10, 10), rect(250, 0, 260, 10)]);
  await one("tiles open line only", "tiles", { w: 50, h: 50 }, [wave(60)]);

  // ---- Musterfüllung ----
  const pat = (name: string, params: Record<string, any>, A: any[], M: any[]) => add("pattern " + name, graph([["a", "source", src(A)], ["m", "source", src(M)],
    ["x", "pattern", params]], [["a", "shapes", "x", "area"], ["m", "shapes", "x", "motif"]]));
  await pat("plain", { gapX: 2, gapY: 2 }, [rect(0, 0, 60, 40)], [circle(0, 0, 3)]);
  await pat("brick and clip", { gapX: 1, gapY: 1, brick: true, clip: true }, [circle(30, 30, 30)], [rect(0, 0, 6, 4, { laserLayerId: "L3" })]);
  await pat("clip with a hole in the area", { gapX: 3, gapY: 3, clip: true }, [rect(0, 0, 50, 50, { groupId: "a" }), rect(15, 15, 35, 35, { groupId: "a" })], [circle(0, 0, 4), rect(10, 0, 12, 2)]);
  await pat("motif of two parts and an open line", { gapX: 4, gapY: 4 }, [rect(0, 0, 80, 40)], [rect(0, 0, 4, 4), circle(8, 2, 2), wave(3)]);
  await pat("motif bigger than the area", { gapX: 1, gapY: 1 }, [rect(0, 0, 10, 10)], [rect(0, 0, 50, 50)]);
  await pat("too small", { gapX: 0, gapY: 0 }, [rect(0, 0, 10, 10)], [poly([[0, 0], [0.1, 0], [0.1, 0.1]])]);
  await pat("too small in height", { gapX: 0, gapY: 0 }, [rect(0, 0, 10, 10)], [poly([[0, 0], [5, 0], [5, 0.1]])]);
  await pat("negative gap", { gapX: -2, gapY: -1 }, [rect(0, 0, 30, 20)], [rect(0, 0, 4, 4)]);
  await pat("too many", { gapX: 0, gapY: 0 }, [rect(0, 0, 400, 400)], [rect(0, 0, 2, 2)]);
  await pat("none fits", { gapX: 1, gapY: 1 }, [rect(0, 0, 5, 5)], [rect(0, 0, 4.9, 4.9)]);
  await pat("area only lines", { gapX: 1, gapY: 1 }, [wave(10)], [rect(0, 0, 2, 2)]);
  await add("pattern without motif", graph([["a", "rect"], ["x", "pattern"]], [["a", "shapes", "x", "area"]]));

  // ---- Bilder ----
  const im = (name: string, type: string, params: Record<string, any>, picture: any = pic(), shapes?: any[]) => add("image " + name, graph(
    [["s", "source", src([picture, ...(shapes || [])])], ["x", type, params], ["o", "output"]],
    [["s", "image", "x", "image"], ["x", "image", "o", "image"], ...(shapes ? [["s", "shapes", "x", "shapes"] as Link] : [])]));
  await add("source with image and shapes", graph([["s", "source", src([rect(0, 0, 5, 5), pic(), circle(9, 9, 2)])], ["o", "output"]],
    [["s", "shapes", "o", "shapes"], ["s", "image", "o", "image"]]));
  await one("source empty", "source", src([]));
  await one("source data missing", "source", { live: false, shapes: null });
  await add("source live goes along as the window's result", graph([["s", "source", { live: true, shapes: [rect(0, 0, 5, 5)] }], ["t", "transform", { dx: 2 }]],
    [["s", "shapes", "t", "shapes"]]));
  await one("source image without settings", "source", src([{ ...pic(), img: undefined }]));
  await im("remove background", "bgRemove", { tol: 40 });
  await im("remove background limits", "bgRemove", { tol: 200 });
  await im("remove background text", "bgRemove", { tol: "x" });
  await im("curve", "curve", { shadows: 30, mids: -80, lights: 10 });
  await im("curve keeps own adjust", "curve", { shadows: -10 }, image([[0, 0], [20, 0], [20, 10], [0, 10]], { adjust: { contrast: 15, gamma: 1.4 } }));
  await im("adjust", "adjust", { brightness: 150, contrast: -20, gamma: 0.1, sharpen: 50, invert: true });
  await im("adjust defaults", "adjust", { brightness: null, contrast: "a", gamma: "b", sharpen: undefined, invert: 0 });
  await im("engrave halftone", "engrave", { method: "halftone", cell: 1, angle: 30, threshold: 70, interval: 5 });
  await im("engrave unknown method", "engrave", { method: "bogus", cell: 90, threshold: -5, interval: 0 });
  await im("size", "imgSize", { w: 50, x: 5, y: 7 });
  await im("size tiny", "imgSize", { w: 0, x: -3, y: 0 });
  await im("size of a turned image", "imgSize", { w: 30, x: 0, y: 0 }, image([[10, 0], [40, 20], [30, 35], [0, 15]]));
  await im("size of a flat image", "imgSize", { w: 30 }, image([[10, 10], [10, 10], [10, 10], [10, 10]]));
  await im("size with three corners", "imgSize", { w: 30 }, { ...pic(), points: P([[0, 0], [10, 0], [10, 10]]) });
  await im("mask", "mask", {}, pic(), [rect(20, 20, 40, 40), circle(30, 30, 5)]);
  await im("mask on a turned image", "mask", {}, image([[10, 0], [40, 20], [30, 35], [0, 15]]), [rect(15, 10, 25, 20)]);
  await im("mask from open lines", "mask", {}, image([[0, 0], [20, 0], [20, 10], [0, 10]], { mask: [[{ u: 0, v: 0 }, { u: 1, v: 0 }, { u: 1, v: 1 }]] }), [wave(5)]);
  await im("mask on a flat image", "mask", {}, image([[5, 5], [5, 5], [5, 5], [5, 5]]), [rect(0, 0, 9, 9)]);
  await add("image nodes without image", graph([["a", "bgRemove"], ["b", "curve"], ["c", "adjust"], ["d", "engrave"], ["e", "imgSize"], ["f", "mask"]], []));
  await add("image chain", graph([["s", "source", src([pic(), rect(15, 15, 30, 30)])], ["a", "adjust", { contrast: 30 }], ["b", "engrave", { method: "lines" }],
    ["c", "imgSize", { w: 80 }], ["d", "mask"], ["o", "output"]],
    [["s", "image", "a", "image"], ["a", "image", "b", "image"], ["b", "image", "c", "image"], ["c", "image", "d", "image"], ["s", "shapes", "d", "shapes"],
      ["d", "image", "o", "image"], ["s", "shapes", "o", "shapes"]]));
  await add("mask with a number on shapes, no image", graph([["v", "number"], ["m", "mask"]], [["v", "value", "m", "shapes"]], true));
  await add("mask with a number on shapes and an image", graph([["s", "source", src([pic()])], ["v", "number"], ["m", "mask"]],
    [["s", "image", "m", "image"], ["v", "value", "m", "shapes"]], true));

  // ---- Zahnrad ----
  await one("gear", "gear", {});
  await one("gear small (undercut) with bore", "gear", { teeth: 8, module: 1.5, bore: 4 });
  await one("gear with holes", "gear", { teeth: 60, module: 2, bore: 10, holes: 5 });
  await one("gear holes without room", "gear", { teeth: 14, module: 1, bore: 6, holes: 6 });
  await one("gear holes without room, no undercut", "gear", { teeth: 20, module: 0.5, bore: 4, holes: 6 });
  await one("gear bore too big", "gear", { teeth: 20, module: 1, bore: 30 });
  await one("gear limits", "gear", { teeth: 2, module: 50, bore: -3, holes: 40 });
  await one("gear big module, many teeth", "gear", { teeth: 120, module: 0.1, bore: 0 });
  await one("gear values as text", "gear", { teeth: "17", module: "1.25", bore: "x" });

  // ---- Formen-Bibliothek und Dogbones ----
  for (const sh of SHAPES) await one("library " + sh.id, "libShape", { shape: sh.id, size: 40 });
  await one("library unknown shape", "libShape", { shape: "nope" });
  await one("library shape not a text", "libShape", { shape: 5, size: 0 });
  const pocketWithIsland = () => [rect(0, 0, 60, 40, { millingMode: "pocket" }), rect(20, 10, 40, 30, { millingMode: "outside" }), rect(70, 0, 100, 30, { millingMode: "inside" })];
  await one("dogbones", "dogbone", { tool: 6 }, [rect(0, 0, 40, 30), rect(10, 10, 20, 20), poly([[50, 0], [80, 0], [80, 20], [65, 20], [65, 30], [50, 30]])]);
  await one("t-bones", "dogbone", { tool: 4, bone: "tbone" }, [rect(0, 0, 40, 30), rect(10, 10, 30, 14, { millingMode: "inside" })]);
  await one("dogbones pocket with island", "dogbone", { tool: 3 }, pocketWithIsland());
  await one("dogbones edges too short", "dogbone", { tool: 20 }, [rect(0, 0, 8, 8), rect(2, 2, 4, 4, { millingMode: "inside" })]);
  await one("dogbones no corners", "dogbone", { tool: 3 }, [circle(10, 10, 5), wave(8)]);
  await one("dogbones nothing", "dogbone", { tool: 3 }, []);
  await one("dogbones tiny tool", "dogbone", { tool: 0 }, [rect(0, 0, 20, 20), rect(5, 5, 15, 15, { millingMode: "inside" })]);

  // ---- Mit Knoten, die Rust noch nicht rechnet (das Fenster liefert ihr Ergebnis mit) ----
  await one("single-line text", "text", { text: "Hallo Welt", font: "Relief SingleLine", size: 12 });
  await one("single-line text, two lines, spacing", "text", { text: "AT\nVW", font: "Relief SingleLine", size: 0, spacing: 1.5 });
  await one("single-line text, only spaces", "text", { text: "  \t ", font: "Relief SingleLine" });
  await one("single-line text from a number", "text", { text: 42, font: "Relief SingleLine", size: "8" });
  await add("single-line text into offset and frame", graph([["t", "text", { text: "OK", font: "Relief SingleLine", size: 20 }], ["f", "frame", { margin: 3 }],
    ["o", "offset", { dist: 1 }]], [["t", "shapes", "f", "shapes"], ["f", "shapes", "o", "shapes"]]));
  await add("text into a frame", graph([["t", "text", { text: "Ab" }], ["f", "frame", { margin: 2 }]], [["t", "shapes", "f", "shapes"]]));
  await add("boolean then offset and output", graph([["a", "rect", { w: 40, h: 20 }], ["b", "circle", { d: 30 }], ["u", "boolean", { op: "union" }],
    ["o", "offset", { dist: 2 }], ["out", "output"]], [["a", "shapes", "u", "a"], ["b", "shapes", "u", "b"], ["u", "shapes", "o", "shapes"], ["o", "shapes", "out", "shapes"]]));
  await add("tiles then layer (beds pass through)", graph([["s", "source", src([rect(0, 0, 500, 200), circle(450, 100, 30)])], ["t", "tiles", { w: 300, h: 300 }],
    ["l", "layer", { mode: "inside" }]], [["s", "shapes", "t", "shapes"], ["t", "shapes", "l", "shapes"]]));
  await add("gear then fillet and polar", graph([["g", "gear", { teeth: 12, module: 2, bore: 5 }], ["f", "fillet", { r: 0.3 }], ["p", "polar", { count: 3, radius: 40 }]],
    [["g", "shapes", "f", "shapes"], ["f", "shapes", "p", "shapes"]]));
  await add("tiles keep ids for boolean", graph([["s", "source", src([rect(0, 0, 100, 40), rect(120, 0, 150, 40)])], ["t", "tiles", { w: 100, h: 100 }], ["u", "boolean", { op: "union" }]],
    [["s", "shapes", "t", "shapes"], ["t", "shapes", "u", "a"]]));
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
  await add("number link into the output", graph([["v", "number", { value: 3 }], ["o", "output"]], [["v", "value", "o", "shapes"]], true));
  await add("number link into a shapes input", graph([["v", "number", { value: 3 }], ["b", "fillet"]], [["v", "value", "b", "shapes"]], true));
  await add("shapes link into a number port", graph([["a", "rect"], ["b", "rect", { w: 15 }]], [["a", "shapes", "b", "w"]], true));
  await add("order follows links, not the list", graph([["d", "array", { cols: 2 }], ["c", "fillet", { r: 1 }], ["b", "place", { x: 5 }], ["a", "rect"]],
    [["a", "shapes", "b", "shapes"], ["b", "shapes", "c", "shapes"], ["c", "shapes", "d", "shapes"]]));

  assert.ok(cases.length >= 200, "cases: " + cases.length);
  // jeder Rust-Knoten kommt mindestens einmal vor
  const seen = new Set(cases.flatMap(c => (c.job as any).nodes.map((x: any) => x.type)));
  for (const k of RUST_NODES) assert.ok(seen.has(k), "no case for " + k);
  const out = JSON.stringify(cases) + "\n";
  // mandala and puzzle nodes come from Rust now (own field order, last digits): the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  else near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
  // „Aufs Bett“: Formen aus Rust (nodegraph.rs `place`) müssen genau diese sein
  assert.ok(places.length >= 150, "place cases: " + places.length);
  const placeOut = JSON.stringify(places) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(placeFile, gzipSync(placeOut, { level: 9 }));
  else near(JSON.parse(placeOut), JSON.parse(gunzipSync(readFileSync(placeFile)).toString()), "place fixture");
});

// „Aufs Bett“ in der Vorschau (WebAssembly): Rusts Formen werden genommen, wenn sie genau die des Fensters sind – mit den
// Bilddaten des Fensters; weicht etwas ab, bleiben die des Fensters
const wasm = new URL("../public/wasm/cnc_core.wasm", import.meta.url);
test("node graph: place on bed takes Rust's shapes when they are the window's", { skip: !existsSync(wasm) && "public/wasm/cnc_core.wasm not built" }, async () => {
  assert.ok(await loadRustNow(readFileSync(wasm)), "loaded");
  const { rustNow } = await import("../src/wasm/rustNow.ts");
  const cases = JSON.parse(gunzipSync(readFileSync(placeFile)).toString());
  let taken = 0, images = 0, last = 0;
  for (const c of cases) {
    const r = rustNow<any>("node_graph_place", { job: c.job });
    assert.ok(r, "answer " + c.name);
    for (const [id, want] of Object.entries(c.want.placed) as [string, any][]) {
      if (!want) continue;
      // so hat es das Fenster: Bilder mit Bilddaten
      const win = JSON.parse(JSON.stringify(want));
      for (const s of win.shapes) if (s.type === "image") { s.img.src = "data:image/png;base64,WIN"; images++; }
      const got = pickPlaced(win, r.placed[id]);
      // gleich wie über JSON (-0 und 0 sind dort dasselbe)
      if (got === r.placed[id]) { assert.equal(firstDiff(got, win), "", c.name); taken++; }
      else {
        // WebAssembly rechnet sin/cos mit libm: manchmal eine Stelle anders als das Fenster – dann gilt das Fenster
        // (in der App rechnet Rust über die Tauri-Brücke bitgenau gleich, siehe cargo test same_placement_as_typescript)
        assert.equal(got, win, "window " + c.name);
        assert.match(firstDiff(r.placed[id], { ...want }), /: -?\d+\.\d{12,} vs -?\d+\.\d{12,}$/, "only a last-digit difference " + c.name);
        last++;
      }
      // eine Abweichung: dann die Formen des Fensters
      if (want.shapes.length) {
        const bent = JSON.parse(JSON.stringify(r.placed[id]));
        bent.shapes[0].millingDepth = -99;
        assert.equal(pickPlaced(win, bent, "test bent"), win, "window on a difference " + c.name);
      }
    }
  }
  assert.ok(taken >= 200 && last <= 40 && images >= 5, `${taken} taken, ${last} with a last-digit difference, ${images} images`);
  // ganzer Weg wie im Fenster: Rust bekommt die Kennungen des Fensters
  const g = graph([["a", "rect", { w: 40, h: 20 }], ["b", "circle", { d: 30 }], ["u", "boolean", { op: "union" }], ["t", "tiles", { w: 25, h: 25, toBeds: true }], ["out", "output"]],
    [["a", "shapes", "u", "a"], ["b", "shapes", "u", "b"], ["u", "shapes", "t", "shapes"], ["t", "shapes", "out", "shapes"]]);
  const res = await gr.evaluate(g, new Map());
  const placed = await placeOutputs(g, res, layers);
  const p = placed.get("out")!;
  assert.ok(p.shapes.length > 1 && p.beds.some(b => b > 0), "tiles on several beds");
  assert.ok(p.shapes.every(s => s.ngOut === "out" && typeof s.id === "string" && s.id !== "?" && s.ngBed === undefined && s.ngShift === undefined));
});
