import "./rustGen.ts"; // loads the WebAssembly (stored lists are checked only in Rust)
// Splitting a large part for laser and plasma: TypeScript (src/splitBeam.ts) and Rust (src-tauri/src/splitbeam.rs) must pick
// the same cutting layers and give every shape the same cut/fill/line, kerf and margin, and the same fingerprint. Pinned in
// tests/fixtures/splitbeam-cases.json.gz; `cargo test same_split_beams` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/splitBeamRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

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
G.window ??= { dispatchEvent() {}, addEventListener() {} };
G.CustomEvent ??= class { type: string; constructor(type: string) { this.type = type; } };
G.Event ??= class { type: string; constructor(type: string) { this.type = type; } };
G.document ??= { getElementById: () => null, createElement: () => ({}), addEventListener() {} };

const ll = await import("../src/laserLayers.ts");
const pc = await import("../src/plasmaCuts.ts");
const sbr = await import("../src/splitBeamRust.ts");
const st = await import("../src/shapeTransform.ts");
const file = new URL("./fixtures/splitbeam-cases.json.gz", import.meta.url);

const PX = st.MM_TO_PIXEL;
let n = 0;
const poly = (l: [number, number][], closed = true, extra: Record<string, unknown> = {}) => ({ ...st.createPolyline(l.map(([x, y]) => ({ x: x * PX, y: y * PX })), closed, closed ? "outside" : "on-line"), id: "s" + ++n, ...extra });
const rect = (x: number, y: number, w: number, h: number, extra: Record<string, unknown> = {}) => poly([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true, extra);

test("split beams: pinned result for Rust (splitbeam-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const run = (name: string, kind: "laser" | "plasma", shapes: any[], setup: any) =>
    // only Rust works the beams out now (sbr.beamsNow); the pinned answers were recorded when TypeScript did it too
    cases.push({ name, job: sbr.beamJob(kind, shapes, setup), want: JSON.parse(JSON.stringify(sbr.beamsNow(kind, shapes, setup))) });

  // ---- Laser ----
  const layers = [
    { id: "L1", name: "Schnitt", color: "#ff0000", mode: "line", power: 90, speed: 300, passes: 2, leadIn: 1.5 },
    { id: "L2", name: "Gravur", color: "#0000ff", mode: "fill", power: 30, speed: 3000, passes: 1, leadIn: 0 },
    { id: "L3", name: "Beides", color: "#00ff00", mode: "fill+line", power: 60, speed: 200, passes: 3, leadIn: 4 },
    { id: "L4", name: "Leicht", color: "#ffff00", mode: "line", power: 20, speed: 1000, passes: 1, leadIn: 0 }
  ];
  ll.applySyncedLayers(layers, layers.map(l => l.id));
  ll.setActiveLayer("L4");
  const shapes = () => [
    rect(0, 0, 100, 60, { laserLayerId: "L1" }), rect(10, 10, 20, 20, { laserLayerId: "L2" }), rect(40, 10, 20, 20, { laserLayerId: "L3" }),
    rect(70, 10, 20, 20), poly([[0, 0], [50, 50]], false, { laserLayerId: "L1" }), rect(5, 5, 3, 3, { laserLayerId: "L1", keepOut: true }),
    { type: "image", id: "img1", x: 0, y: 0, w: 40, h: 20, points: [{ x: 0, y: 0 }, { x: 80, y: 0 }, { x: 80, y: 40 }, { x: 0, y: 40 }], img: { src: "data:x", overscan: 2.5 } },
    { type: "image", id: "img2", x: 0, y: 0, w: 40, h: 20, img: { src: "" } },
    rect(200, 0, 10, 10, { laserLayerId: "nope" })
  ];
  for (const [kerf, offsets, avoid] of [[0, [], false], [0.15, [{ mm: 0.3 }, { mm: -0.5 }], true], [-1, [{ mm: "x" }], false], [0.2, [{ mm: 1 }], true]] as [number, any[], boolean][]) {
    ll.laserSettings.kerf = kerf; ll.laserSettings.scanOffsets = offsets; ll.laserSettings.avoidCut = avoid;
    for (const setup of [null, { cutLayers: [] }, { cutLayers: ["L4"] }, { cutLayers: ["L2", "L3", "zz"] }, { cutLayers: ["L1", "L3"] }])
      run(`laser kerf ${kerf} ${offsets.length} offsets avoid ${avoid} setup ${JSON.stringify(setup)}`, "laser", shapes(), setup);
  }
  // nur Füll-Ebenen, gleiche Kraft (die erste gewinnt), aktive Ebene als Rückfall
  ll.laserSettings.kerf = 0.1; ll.laserSettings.scanOffsets = []; ll.laserSettings.avoidCut = false;
  run("laser only fill layers", "laser", [rect(0, 0, 50, 50, { laserLayerId: "L2" })], null);
  const same = [{ id: "A", name: "a", color: "#111111", mode: "line", power: 50, speed: 500, passes: 1 }, { id: "B", name: "b", color: "#222222", mode: "line", power: 50, speed: 500, passes: 1 }];
  ll.applySyncedLayers(same, ["A", "B"]);
  run("laser equal energy", "laser", [rect(0, 0, 50, 50, { laserLayerId: "B" }), rect(60, 0, 50, 50, { laserLayerId: "A" })], null);
  ll.setActiveLayer("B");
  run("laser active layer as fallback", "laser", [rect(0, 0, 50, 50), rect(60, 0, 50, 50, { laserLayerId: "" })], null);

  // ---- Plasma ----
  const cuts = [
    { id: "P1", name: "3 mm", color: "#ff8800", speed: 2000, kerf: 1.5, leadIn: 3, leadOut: 2 },
    { id: "P2", name: "fein", color: "#8800ff", speed: 1000, kerf: 0.8, leadIn: 0, leadOut: 0 },
    { id: "P3", name: "neg", color: "#00ffff", speed: 1000, kerf: -1, leadIn: -2, leadOut: 7 }
  ];
  pc.applySyncedCuts(cuts, cuts.map(c => c.id));
  pc.setActiveCut("P2");
  const pshapes = () => [rect(0, 0, 100, 60, { plasmaCutId: "P1" }), rect(10, 10, 20, 20, { plasmaCutId: "P1", millingMode: "inside" }), rect(40, 10, 20, 20, { plasmaCutId: "P3" }),
    poly([[0, 0], [50, 50]], false, { plasmaCutId: "P1" }), rect(70, 10, 20, 20), rect(0, 70, 10, 10, { millingMode: "" }), rect(0, 90, 10, 10, { plasmaCutId: "x", millingMode: "on-line" })];
  for (const avoid of [true, false]) {
    pc.plasmaSettings.avoidCut = avoid;
    run(`plasma avoid ${avoid}`, "plasma", pshapes(), null);
  }

  assert.ok(cases.length >= 12, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/splitBeamRust.test.ts after a wanted change");
});
