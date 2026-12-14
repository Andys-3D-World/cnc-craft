// REFERENCE OF THE APP for the node graph of the native trial app (native/src/ngcalc.rs).
// Runs the app's own graph code in node with the WebAssembly core: src/nodes/graph.ts (evaluate: order, cache keys,
// number ports), nodeDefs.ts + nodeRust.ts (each node in Rust, copies laid by the window, "live" sources) and
// placeOutputs ("put on the bed"). Math.random is seeded, so the fixture is the same on every run; the shape ids are
// renumbered by the native test anyway. Not here (they need the browser's canvas): outline-font text and nesting.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/ng-fixtures.ts
// writes native/tests/fixtures/ng-twins.json; `cd native && cargo test --release ngcalc` compares.
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

type G = { nodes: { id: string; type: string; x: number; y: number; params: Record<string, any> }[]; links: { from: string; out: string; to: string; inp: string }[] };
interface Case { name: string; recipe?: string; graph?: G; patch?: Record<number, Record<string, any>>; bed?: any[]; layers?: string[] }

let sid = 0;
const poly = (pts: [number, number][], extra: Record<string, unknown> = {}) => {
  const points = pts.map(([x, y]) => ({ x: x * 2, y: y * 2 }));
  const xs = points.map(p => p.x), ys = points.map(p => p.y);
  return { id: "s" + ++sid, type: "polyline", points, closed: true, x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys), rotation: 0, millingMode: "outside", millingDepth: -2, ...extra };
};
const circle = (cx: number, cy: number, r: number, extra: Record<string, unknown> = {}) =>
  ({ id: "s" + ++sid, type: "circle", x: cx * 2, y: cy * 2, w: r * 2, h: r * 2, rotation: 0, millingMode: "outside", millingDepth: -2, ...extra });
const node = (id: string, type: string, params: Record<string, any> = {}, x = 0, y = 0) => ({ id, type, x, y, params });
const link = (from: string, out: string, to: string, inp: string) => ({ from, out, to, inp });

const twoParts = [poly([[0, 0], [20, 0], [20, 10], [0, 10]], { groupId: "gA" }), circle(10, 5, 3, { groupId: "gA" }), poly([[30, 0], [40, 0], [35, 8]])];
const big = poly([[0, 0], [700, 0], [700, 500], [0, 500]]);
const onBed = { ...twoParts[2], points: [{ x: 60, y: 0 }, { x: 80, y: 0 }, { x: 70, y: 30 }], x: 60, y: 0, w: 20, h: 30 };

const CASES: Case[] = [
  { name: "coasters", recipe: "coasters" },
  { name: "sign", recipe: "sign" },
  { name: "flower", recipe: "flower" },
  { name: "stitch", recipe: "stitch" },
  { name: "mandala-set", recipe: "mandalaSet" },
  { name: "star-ring", recipe: "starRing" },
  { name: "name-tag-single-line", recipe: "nameTag", patch: { 0: { font: "Relief SingleLine", text: "Andy" } } },
  { name: "slate-without-image", recipe: "slate" },
  { name: "tiles-to-beds", recipe: "tiles", patch: { 0: { shapes: [big] } } },
  {
    name: "source-turn-polar-numbers",
    graph: {
      nodes: [
        node("src", "source", { live: false, shapes: twoParts }), node("n1", "number", { value: 4 }), node("m1", "math", { a: 0, op: "add", b: 1 }),
        node("tr", "transform", { dx: 5, dy: -3, angle: 30, scale: 120, mirror: "none" }), node("pol", "polar", { count: 3, radius: 40, turn: true }),
        node("arr", "array", { cols: 2, rows: 1, gapX: 4, gapY: 0 }), node("out", "output", {}),
      ],
      links: [link("n1", "value", "m1", "a"), link("m1", "value", "pol", "count"), link("src", "shapes", "tr", "shapes"), link("tr", "shapes", "pol", "shapes"),
        link("pol", "shapes", "arr", "shapes"), link("arr", "shapes", "out", "shapes")],
    },
  },
  {
    name: "live-source-and-remove",
    bed: [onBed, circle(90, 90, 4)],
    graph: {
      nodes: [node("src", "source", { live: true, shapes: [twoParts[2]] }), node("off", "offset", { dist: 2, dir: "out", keep: true }), node("out", "output", { removeSrc: true })],
      links: [link("src", "shapes", "off", "shapes"), link("off", "shapes", "out", "shapes")],
    },
  },
  {
    name: "gear-puzzle-lib-two-outputs",
    layers: ["L1", "L2"],
    graph: {
      nodes: [
        node("g", "gear", { teeth: 9, module: 1.5, bore: 4 }), node("lay", "layer", { layer: "L2", depth: -3 }), node("o1", "output", {}),
        node("pz", "puzzle", {}), node("lib", "libShape", { shape: "heart", size: 40 }), node("mg", "merge", {}), node("o2", "output", {}),
        node("dv", "math", { a: 1, op: "div", b: 0 }), node("r", "rect", { w: 10, h: 5, r: 1 }), node("ms", "measure", {}),
      ],
      links: [link("g", "shapes", "lay", "shapes"), link("lay", "shapes", "o1", "shapes"), link("pz", "shapes", "mg", "a"), link("lib", "shapes", "mg", "b"),
        link("mg", "shapes", "o2", "shapes"), link("dv", "value", "r", "w"), link("r", "shapes", "ms", "shapes")],
    },
  },
];

async function runCase(c: Case) {
  // fester Zufall (Kennungen der Kopien)
  let s = 0x2545f491;
  Math.random = () => { s ^= s << 13; s ^= s >>> 17; s ^= s << 5; return ((s >>> 0) % 1_000_000) / 1_000_000; };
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
      if (url.endsWith(".ts") && url.includes("/src/")) {
        const source = ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
        return { format: "module", shortCircuit: true, source };
      }
      return next(url, ctx);
    }
  });
  const g = globalThis as any, store = new Map<string, string>();
  g.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
  g.window = { dispatchEvent() {}, addEventListener() {}, cncState: { shapes: JSON.parse(JSON.stringify(c.bed ?? [])) } };
  g.CustomEvent = class { type: string; constructor(type: string) { this.type = type; } };
  g.Event = class { type: string; constructor(type: string) { this.type = type; } };

  const RN = await import("../../src/wasm/rustNow.ts");
  if (!await RN.loadRustNow(readFileSync(new URL("../../public/wasm/cnc_core.wasm", import.meta.url)))) throw new Error("public/wasm/cnc_core.wasm missing – node scripts/buildWasm.mjs");
  const gr = await import("../../src/nodes/graph.ts");
  const { registerAllNodes } = await import("../../src/nodes/nodeDefs.ts");
  const { placeOutputs } = await import("../../src/nodes/nodeRust.ts");
  const LL = await import("../../src/laserLayers.ts");
  registerAllNodes();
  // Laser-Ebenen der Probe (getLayers): nur die Kennungen zählen
  const layers = LL.getLayers();
  if (c.layers) layers.splice(0, layers.length, ...c.layers.map(id => ({ ...(layers[0] ?? {}), id, name: id }) as any));

  let graph: G;
  if (c.recipe) {
    const r = gr.recipeGraph(c.recipe) as G;
    // feste Knoten-Namen (die Vorlage vergibt zufällige)
    const names = new Map(r.nodes.map((n, i) => [n.id, "k" + i]));
    graph = { nodes: r.nodes.map(n => ({ ...n, id: names.get(n.id)! })), links: r.links.map(l => ({ ...l, from: names.get(l.from)!, to: names.get(l.to)! })) };
    for (const [i, p] of Object.entries(c.patch ?? {})) Object.assign(graph.nodes[+i].params, p);
  } else graph = c.graph!;
  const input = JSON.parse(JSON.stringify(graph));
  const res = await gr.evaluate(graph as any, new Map());
  const results: Record<string, any> = {};
  for (const n of graph.nodes) {
    const r = res.get(n.id);
    if (r) results[n.id] = { error: r.error ?? null, warn: r.warn ? { key: r.warn.key, vars: r.warn.vars ?? null } : null, out: r.out };
  }
  const placed = [...placeOutputs(graph as any, res)].map(([id, p]) => [id, p.shapes, p.beds]);
  return { graph: input, layers: LL.getLayers().map(l => l.id), bed: c.bed ?? [], results: JSON.parse(JSON.stringify(results)), placed };
}

const at = process.argv.indexOf("--case");
if (at >= 0) {
  const c = CASES[Number(process.argv[at + 1])];
  process.stdout.write("\u0001" + JSON.stringify(await runCase(c)));
} else {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    const errs = Object.values(res.results).filter((x: any) => x.error).length;
    console.log(`${c.name}: ${Object.keys(res.results).length} nodes, ${errs} errors, ${res.placed.map((p: any) => p[1].length).join("+")} placed`);
    return { name: c.name, ...res };
  });
  writeFileSync(new URL("./fixtures/ng-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
