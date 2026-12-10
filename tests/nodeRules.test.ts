// Node editor: node table, ready-made graphs, rules of the graph (wires, loops, order, stored graphs) – all in Rust now
// (src-wasm/nodedefs.rs, src-wasm/noderules.rs). Pinned answers of the old TypeScript: tests/fixtures/node-rules-pinned.json.gz
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { pinned } from "./pinned.ts";

// Pfade ohne Endung und JSON ohne Attribut wie unter Vite (wie in nodeGraph.test.ts)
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
assert.ok(await rn.loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm");
const gr = await import("../src/nodes/graph.ts");
const nd = await import("../src/nodes/nodeDefs.ts");
const gs = await import("../src/nodes/graphStore.ts");
nd.registerAllNodes();

const json = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));

/** Eingänge eines Knotens: feste + Zahlen-Eingänge der Einstellungen */
const inputsOf = (d: any): any[] => [...d.inputs, ...d.params.filter((p: any) => p.port).map((p: any) => ({ name: p.key, type: "number" }))];
const portOf = (g: any, id: string, port: string, dir: "in" | "out") => {
  const d: any = gr.nodeDef(g.nodes.find((n: any) => n.id === id)?.type ?? "");
  return (d ? dir === "out" ? d.outputs : inputsOf(d) : []).find((p: any) => p.name === port)?.type ?? null;
};
/** fester Zufall (mulberry32) */
function rng(seed: number) {
  return () => { seed = (seed + 0x6d2b79f5) | 0; let x = Math.imul(seed ^ (seed >>> 15), 1 | seed); x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x; return ((x ^ (x >>> 14)) >>> 0) / 4294967296; };
}
/** zufällige Kennungen der Knoten durch n0, n1 … ersetzen */
function plainIds(g: any) {
  const ids = new Map<string, string>(g.nodes.map((n: any, i: number) => [n.id, "n" + i]));
  return json({ nodes: g.nodes.map((n: any) => ({ ...n, id: ids.get(n.id) })), links: g.links.map((l: any) => ({ ...l, from: ids.get(l.from), to: ids.get(l.to) })) });
}

// ---- was der Editor von den Knoten weiß ----
function table() {
  return json(gr.allNodeDefs().map((d: any) => ({
    type: d.type, cat: d.cat, icon: d.icon, inputs: d.inputs, outputs: d.outputs, anyWhen: !!d.anyWhen,
    params: d.params.map((p: any) => ({ key: p.key, kind: p.kind, def: p.def, min: p.min, max: p.max, step: p.step, port: !!p.port, label: p.label || "", options: nd.optionList(p) })),
    made: (({ id, ...n }: any) => ({ ...n, id: /^n[0-9a-z]+$/.test(id) }))(gr.createNode(d.type, 3, -4)),
    shown: SHOWN.map(extra => shownOf(d, extra)),
  })));
}
const SHOWN = [{}, { method: "threshold" }, { method: "halftone" }, { method: "lines" }, { method: "stipple" }, { method: "spiral" }, { method: "waves" },
  { method: "crosshatch" }, { method: "bayer" }, { method: 5 }, { method: null }, { frameShape: "oval" }, { frameShape: "rect" }, { frameShape: null }];
const shownOf = (d: any, extra: any) => {
  const n = gr.createNode(d.type, 0, 0)!;
  return nd.shownParams({ ...n, params: { ...n.params, ...extra } });
};

// ---- mitgelieferte Vorlagen und der Startpunkt ----
function graphs() {
  return { recipes: nd.RECIPES.map((r: any) => ({ id: r.id, icon: r.icon, graph: plainIds(gr.recipeGraph(r.id)) })), start: plainIds(gs.defaultGraph()) };
}

// ---- gespeicherte Graphen prüfen ----
const ODD: any[] = [5, 0, -3.5, 1e308, 0.1, "5", " 7 ", "0x10", "abc", "", "jarvis", "Infinity", null, true, false, [], [3], ["4"], [1, 2], [[8]], {}, { a: 1 }, [{ id: "x", type: "rect", x: 1 }],
  "x".repeat(900), "äöü€".repeat(200), "Linie 1\nLinie 2", undefined];
/** eine Leitung zwischen zwei Anschlüssen, die es gibt */
function fitting(nodes: any[], one: (l: any[]) => any) {
  const a = one([...nodes, {}]), b = one([...nodes, {}]), da = gr.nodeDef(a?.type), db = gr.nodeDef(b?.type);
  return { from: a?.id, out: da?.outputs.length ? one(da.outputs).name : "shapes", to: b?.id, inp: db ? one([...inputsOf(db), { name: "shapes" }]).name : "a" };
}
const TYPES = () => [...gr.allNodeDefs().map((d: any) => d.type), "gibtsnicht", "__proto__", "constructor", "", 5, null, undefined];
const IDS = ["a", "b", "c", "n1", "n2", "n3", "a-b_c", "x".repeat(40), "x".repeat(41), "", "a b", "ä", "<b>", 5, null, undefined];
function storedGraphs() {
  const r = rng(7), one = (l: any[]) => l[Math.floor(r() * l.length)];
  const out: any[] = [];
  for (let k = 0; k < 400; k++) {
    const types = r() < 0.5 ? TYPES() : ["rect", "merge", "boolean", "output", "source", "engrave", "text", "measure", "circle"];
    const nodes = Array.from({ length: Math.floor(r() * 9) }, (_, i) => {
      if (r() < 0.04) return one([null, 7, "x", [], true]);
      const type = one(types), d: any = gr.nodeDef(type);
      const params: any = {};
      for (const p of d?.params ?? []) if (r() < 0.6) params[p.key] = one(ODD);
      return { id: k % 2 ? "n" + i : one(IDS), type, x: one([10, -5, 3.25, "12", "a", null, [4], {}, undefined, true]), y: one([0, 7, "", "8.5", false]), extra: 1,
        params: r() < 0.9 ? params : one([null, "abc", [1, 2], 5, undefined]) };
    });
    const ids = nodes.map((n: any) => n?.id).filter((x: any) => typeof x === "string");
    const ports = ["shapes", "shapes", "shapes", "image", "a", "b", "c", "w", "h", "d", "value", "width", "area", 5, null];
    const links = Array.from({ length: Math.floor(r() * 16) }, () => r() < 0.05 ? one([null, 3, "x", []]) : r() < 0.7 ? fitting(nodes, one) : { from: one([...ids, "zz"]), out: one(ports), to: one([...ids, "zz"]), inp: one(ports), more: 2 });
    out.push(r() < 0.94 ? { nodes, links, name: "x" } : one([{ nodes: 5, links }, { nodes, links: {} }, { nodes: { 0: nodes[0] } }, [], null, undefined, "text", 5, {}]));
  }
  return out;
}

// ---- Regeln der Leitungen ----
function rules() {
  const r = rng(11), one = (l: any[]) => l[Math.floor(r() * l.length)];
  const types = gr.allNodeDefs().map((d: any) => d.type);
  const some = ["rect", "circle", "merge", "boolean", "transform", "output", "source", "measure", "math", "number", "engrave", "mask", "onPath", "polar", "pattern"];
  const out: any[] = [];
  for (let k = 0; k < 120; k++) {
    const g: any = { nodes: Array.from({ length: 2 + Math.floor(r() * 9) }, (_, i) => ({ ...gr.createNode(one(k % 3 ? some : types), 0, 0), id: "n" + i })), links: [] };
    const id = () => r() < 0.04 ? "zz" : one(g.nodes).id;
    const def = (x: string): any => gr.nodeDef(g.nodes.find((n: any) => n.id === x)?.type ?? "");
    const ports = (d: any, dir: "in" | "out") => [...(d ? dir === "in" ? inputsOf(d) : d.outputs : []).map((p: any) => p.name), "shapes"];
    const log: any[] = [];
    for (let q = 0; q < 24; q++) {
      const op = one(["connect", "connect", "connect", "connect", "fitting", "after", "before", "cycle", "downstream", "missing", "ports", "remove"]);
      const a = id(), b = id();
      if (op === "connect") log.push([op, gr.connect(g, a, one(ports(def(a), "out")), b, one(ports(def(b), "in")))]);
      if (op === "fitting") log.push([op, gr.fittingInput(g, a, one(ports(def(a), "out")), b)]);
      if (op === "cycle") log.push([op, gr.makesCycle(g, a, b)]);
      if (op === "downstream") log.push([op, [...gr.downstream(g, a)]]);
      if (op === "missing") log.push([op, g.nodes.map((n: any) => gr.missingInputs(g, n))]);
      if (op === "ports") log.push([op, portOf(g, a, one(ports(def(a), "out")), "out"), portOf(g, b, one(ports(def(b), "in")), "in")]);
      if (op === "after" || op === "before") {
        const n = { ...gr.createNode(one(some), 0, 0)!, id: "m" + q };
        g.nodes.push(n);
        log.push([op, n.type, op === "after" ? gr.attachAfter(g, a, n) : gr.attachBefore(g, a, n)]);
      }
      if (op === "remove" && r() < 0.3) { gr.removeNode(g, a); if (!g.nodes.length) break; }
      log.push(g.links);
    }
    out.push({ types: g.nodes.map((n: any) => n.type), log: json(log) });
  }
  return out;
}

/** Reihenfolge und Werte beim Rechnen (nur Zahlen-Knoten und Formen ohne Zufall) */
async function runs() {
  const r = rng(23), one = (l: any[]) => l[Math.floor(r() * l.length)];
  const out: any[] = [];
  for (let k = 0; k < 60; k++) {
    const g: any = { nodes: Array.from({ length: 3 + Math.floor(r() * 8) }, (_, i) => ({ ...gr.createNode(one(["number", "math", "math", "rect", "measure", "circle", "merge", "offset"]), 0, 0), id: "n" + i })), links: [] };
    for (const n of g.nodes) if (n.type === "number") n.params.value = Math.floor(r() * 50);
    for (let q = 0; q < 30; q++) {
      const a = one(g.nodes), b = one(g.nodes);
      gr.connect(g, a.id, one(gr.nodeDef(a.type)!.outputs.map((p: any) => p.name)), b.id, one(inputsOf(gr.nodeDef(b.type)!).map((p: any) => p.name) || ["x"]) ?? "x");
    }
    // eine kaputte Leitung (ein Kreis aus einer fremden Datei) darf nicht hängen
    if (k % 5 === 0) g.links.push({ from: "n0", out: "shapes", to: "n1", inp: "shapes" }, { from: "n1", out: "shapes", to: "n0", inp: "shapes" });
    const cache = new Map();
    const res = await gr.evaluate(g, cache);
    const again = await gr.evaluate(g, cache);
    out.push({ order: [...res.keys()], keys: [...res.values()].map((x: any) => x.key), same: [...res.keys()].every(id => res.get(id) === again.get(id)),
      out: [...res.values()].map((x: any) => x.error ? "error" : x.out.value ?? x.out.width ?? x.out.shapes?.length ?? null) });
  }
  return json(out);
}

const got: any = { table: table(), graphs: graphs(), stored: storedGraphs().map(x => json(gr.sanitizeGraph(x))), rules: rules(), runs: await runs() };
const want: any = pinned<any>("node-rules");
for (const k of Object.keys(want)) test("node rules as pinned: " + k, () => assert.deepEqual(got[k], want[k]));
test("node rules: enough cases", () => {
  assert.ok(want.table.length >= 38 && want.graphs.recipes.length === 11);
  assert.ok(want.stored.reduce((s: number, g: any) => s + g.links.length, 0) > 30, "links");
  assert.equal(want.rules.length, 120);
});
