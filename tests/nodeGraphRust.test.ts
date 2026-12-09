// Node graph: every node is calculated by Rust (src-tauri/src/nodegraph.rs). This test replays the pinned answers of the old
// TypeScript nodes (tests/fixtures/nodegraph-cases.json.gz, nodegraph-place.json.gz) two ways: the whole graph inside Rust
// (cargo test same_node_results / same_placement does the same) and node by node as the editor does it (src/nodes/graph.ts).
// Nodes Rust does not do (outline text, nesting, test nodes) are in the pinned job as finished results (`given`).
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, existsSync } from "node:fs";
import { gunzipSync } from "node:zlib";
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

const rn = await import("../src/wasm/rustNow.ts");
const { near } = await import("./rustGen.ts");
assert.ok(await rn.loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm");
const gr = await import("../src/nodes/graph.ts");
const { registerAllNodes } = await import("../src/nodes/nodeDefs.ts");
const { placeOutputs } = await import("../src/nodes/nodeRust.ts");
const { shapeToPaths } = await import("../src/shapeTransform.ts");
const { getLayers } = await import("../src/laserLayers.ts");
registerAllNodes();

const load = (name: string): { name: string; job: any; want: any }[] => JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/" + name, import.meta.url))).toString());
const cases = load("nodegraph-cases.json.gz"), places = load("nodegraph-place.json.gz");

/** shapes to compare (as `summarize` in nodegraph.rs): ids and group ids are random, groups are numbered as they come */
function shapesSummary(list: any[]) {
  const groups: string[] = [];
  const v = (x: unknown) => (x === undefined ? null : x);
  return list.map(s => {
    let group: number | null = null;
    if (s.groupId != null) {
      const k = JSON.stringify(s.groupId);
      if (!groups.includes(k)) groups.push(k);
      group = groups.indexOf(k);
    }
    return { type: v(s.type), mode: v(s.millingMode), layer: v(s.laserLayerId), depth: v(s.millingDepth), tool: v(s.toolId), bed: v(s.ngBed), shift: v(s.ngShift), group, paths: paths(s) };
  });
}
const paths = (s: any) => shapeToPaths(s).map((q: any) => ({ pts: q.pts.map((p: any) => [p.x, p.y]), closed: q.closed }));
/** picture to compare: corners and settings without the picture itself */
const imageSummary = (v: any) => ({ type: v.type ?? null, paths: paths(v), img: v.img && typeof v.img === "object" ? { ...v.img, src: undefined } : v.img ?? null });
const summary = (out: Record<string, any>) => Object.fromEntries(Object.entries(out).filter(([, v]) => v !== undefined)
  .map(([k, v]) => [k, Array.isArray(v) ? shapesSummary(v) : typeof v === "number" ? v : v && typeof v === "object" ? imageSummary(v) : null]));
const json = (v: unknown) => JSON.parse(JSON.stringify(v));

/** the pinned graph for the editor's evaluate(): nodes with a finished result become test nodes that return it */
let extra = 0;
function editorGraph(job: any) {
  const g: any = { nodes: job.nodes.map((n: any) => ({ x: 0, y: 0, ...n, params: { ...n.params } })), links: job.links };
  for (const n of g.nodes) {
    if (!(n.id in job.given)) continue;
    const r = job.given[n.id], inputs = job.defs[n.type]?.inputs ?? [];
    n.type = "given" + ++extra;
    gr.registerNode({ type: n.type, cat: "shape", icon: "?", inputs, outputs: [], params: [], run: () => { if (!r || r.error) throw new Error("given"); return structuredClone(r.out); } });
  }
  return g;
}

test("node graph: the editor's evaluate gives the pinned results, node by node in Rust", async () => {
  assert.ok(cases.length >= 200, "cases: " + cases.length);
  assert.deepEqual(getLayers().map((l: any) => l.id), cases[0].job.layers, "laser layers as pinned");
  const seen = new Set<string>();
  for (const c of cases) {
    const g = editorGraph(c.job);
    const before = JSON.stringify(g);
    const res = await gr.evaluate(g, new Map());
    const got: Record<string, unknown> = {};
    for (const n of g.nodes) {
      const r = res.get(n.id);
      if (!r || !(n.id in c.want)) continue;
      seen.add(n.type);
      got[n.id] = { error: !!r.error, warn: r.warn?.key ?? null, out: r.error ? {} : summary(r.out) };
    }
    near(json(got), c.want, c.name);
    assert.equal(JSON.stringify(g), before, "the graph is not changed: " + c.name);
  }
  // every node without its own run() in the editor comes up at least once
  for (const d of gr.allNodeDefs()) if (!["nest", "nullTest"].includes(d.type) && !d.type.startsWith("given")) assert.ok(seen.has(d.type), "no case for " + d.type);
});

test("node graph: whole graphs inside Rust give the pinned results and placements", () => {
  assert.ok(places.length >= 150, "place cases: " + places.length);
  for (const c of cases) near(rn.rustNow("node_graph_check", { job: c.job }), c.want, c.name);
  for (const c of places) near(rn.rustNow("node_graph_place", { job: c.job }), c.want, "place " + c.name);
});

test("node graph: place on bed takes the output node's shapes, pictures keep their data", async () => {
  let shapes = 0, pictures = 0;
  const PIC = "data:image/png;base64,WIN";
  for (const c of places) {
    const g = editorGraph(c.job);
    for (const n of g.nodes) for (const s of Array.isArray(n.params.shapes) ? n.params.shapes : []) if (s.type === "image" && s.img) s.img.src = PIC;
    const placed = placeOutputs(g, await gr.evaluate(g, new Map()));
    for (const [id, want] of Object.entries(c.want.placed) as [string, any][]) {
      if (!want) { assert.equal(placed.get(id), undefined, c.name); continue; }
      const p = placed.get(id)!;
      assert.ok(p, "placed " + c.name);
      assert.deepEqual(p.beds, want.beds, c.name);
      assert.equal(new Set(p.shapes.map(s => s.id)).size, p.shapes.length, "own ids " + c.name);
      // ids and group ids are random: numbered as they come; pictures have the data of the window
      const norm = (list: any[]) => { const ids = new Map<string, number>(); const k = (x: any) => x === undefined ? undefined : ids.get(x) ?? (ids.set(x, ids.size), ids.size - 1);
        return list.map(s => ({ ...s, id: k(s.id), groupId: k(s.groupId), ...(s.img ? { img: { ...s.img, src: "" } } : {}) })); };
      near(json(norm(p.shapes)), json(norm(want.shapes)), "place " + c.name);
      for (const s of p.shapes) { shapes++; if (s.type === "image") { pictures++; assert.equal(s.img.src, c.name === "source image without settings" ? "" : PIC, "picture data " + c.name); } }
    }
  }
  assert.ok(shapes > 1000 && pictures >= 5, `${shapes} shapes, ${pictures} pictures`);
});

test("node graph: number that JSON cannot carry, and a broken wire from a foreign file", async () => {
  const nd = (id: string, type: string, params: any = {}) => { const n = gr.createNode(type, 0, 0)!; return { ...n, id, params: { ...n.params, ...params } }; };
  const g: any = { nodes: [nd("a", "math", { a: 1e308, op: "mul", b: 1e10 }), nd("r", "rect", { w: NaN, h: 20 }), nd("o", "output")],
    links: [{ from: "a", out: "value", to: "r", inp: "w" }, { from: "r", out: "shapes", to: "o", inp: "image" }] };
  const warn = console.warn;
  try {
    console.warn = () => {};
    const res = await gr.evaluate(g, new Map());
    assert.equal(res.get("a")!.out.value, Infinity);
    assert.equal(res.get("r")!.out.shapes[0].w, 0.2, "NaN counts as 0, so the smallest rectangle");
    assert.equal(placeOutputs(g, res).size, 0, "shapes where a picture belongs: nothing is placed");
  } finally { console.warn = warn; }
});
