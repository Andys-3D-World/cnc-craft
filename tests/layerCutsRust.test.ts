import "./rustGen.ts"; // loads the WebAssembly (stored lists are checked only in Rust)
// Laser layers and plasma cuts: TypeScript (src/laserLayers.ts, src/plasmaCuts.ts) and Rust (src-tauri/src/layercuts.rs) must
// clean stored entries and work out effectiveLayer the same way. This test pins the TypeScript answers in
// tests/fixtures/layercuts-cases.json.gz; `cargo test same_layers_and_cuts` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/layerCutsRust.test.ts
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

const ll = await import("../src/laserLayers.ts");
const pc = await import("../src/plasmaCuts.ts");
const { listForRust } = await import("../src/layerCutsRust.ts");
const file = new URL("./fixtures/layercuts-cases.json.gz", import.meta.url);
const copy = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));

test("laser layers and plasma cuts: pinned result for Rust (layercuts-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  const laser = (name: string, raw: unknown) => add("laser: " + name, { op: "laser", raw }, listForRust(copy(raw), ll.sanitizeList(copy(raw))));
  laser("good", [{ id: "L1", name: "Schneiden", color: "#FF4040", mode: "line", power: 100, speed: 300, passes: 2, air: true },
    { id: "L2", name: "Gravieren", color: "#3d8bff", mode: "fill", power: 40, speed: 3000, interval: 0.08, angle: 45, fillKind: "cross" },
    { id: "L4", name: "Beides", mode: "fill+line", power: 80, speed: 800, fillPower: 30, fillSpeed: 4000, fillKind: "rings", zStep: 0.5, material: "Pappel", thickness: 3 }]);
  laser("odd values", [
    { id: "a", power: 150, speed: 0, passes: 2.6, interval: 0, angle: 500, fillKind: "bogus", air: "yes", leadIn: 30, overcut: -1, zStep: 3, thickness: 300 },
    { id: "b", power: "40", speed: "x", passes: 0, interval: "0.25", angle: -400, air: 0, zStep: "0.123", material: 5, notes: "n".repeat(600) },
    { id: "c", power: null, speed: true, passes: 200, zStep: -1, mode: "FILL", fillPower: 120, fillSpeed: -5, material: "m".repeat(80) },
    { id: "d", zStep: null, fillPower: "a", updated: 1700000000000.4, device: "pc-1 ä!" },
    { id: "e", color: "#abc" }, { id: "f", color: ["#00ff00"] }, { id: "g", color: 123456 }, { id: "h", color: "#12345g" }, { id: "i", color: "#ABCDEF\n" }, { id: "j", color: "#ABCDEF0" }
  ]);
  laser("ids and entries", [{ id: "" }, { id: "a b/c" }, { id: "ä😀" }, { id: "x".repeat(70) }, { id: 5 }, null, "L", { id: "ok_.-" }, { name: "no id" }]);
  laser("not a list", { id: "L1" });

  const plasma = (name: string, raw: unknown) => add("plasma: " + name, { op: "plasma", raw }, listForRust(copy(raw), pc.sanitizeList(copy(raw))));
  plasma("good", [{ id: "P1", name: "2 mm", color: "#ff4040", speed: 2500, kerf: 1.5, pierceHeight: 3.8, pierceDelay: 0.3, cutHeight: 1.5, leadIn: 3, thickness: 2, amps: 40 }]);
  plasma("odd values", [
    { id: "a", speed: 0, kerf: 30, pierceHeight: -1, pierceDelay: "2", cutHeight: null, leadIn: 60, leadOut: 7, thickness: 250, amps: 2000, material: "Baustahl S235", notes: 7 },
    { id: "b", speed: "fast", kerf: "", pierceDelay: 31, leadOut: -2, color: "#00FF00", updated: -3, device: 12 },
    { id: "" }, { id: "ö" }, null, { id: 3 }
  ]);
  plasma("not a list", "P1");

  ll.initLaserLayers();
  const eff = (name: string, layerId: string, override: unknown) => {
    const shape = { laserLayerId: layerId, laserOverride: copy(override) };
    // die Ebene kommt wie im Fenster über layerForShape (unbekannt → Standard-Ebene)
    add("effective: " + name, { op: "effective", layer: ll.layerForShape(shape), override }, ll.effectiveLayer(shape));
  };
  for (const id of ["L1", "L2"]) {
    eff(`${id} none`, id, undefined);
    eff(`${id} empty`, id, {});
    eff(`${id} values`, id, { power: 70, speed: 2000, interval: 0.2 });
    eff(`${id} text and limits`, id, { power: "120", speed: 0, interval: "0.005" });
    eff(`${id} card extras`, id, { power: 35, speed: 1200, interval: 0.1, air: true, stage: 3, scanMm: 0.5, zOff: 2 });
    eff(`${id} extras out of range`, id, { air: false, stage: 150, scanMm: -5, zOff: 9 });
    eff(`${id} extras as text`, id, { air: "yes", stage: "3", scanMm: "1", zOff: "2" });
    eff(`${id} zOff zero and negative`, id, { zOff: 0, stage: -2.5, scanMm: 0.125 });
  }
  eff("override is a list", "L1", [1, 2]);
  eff("override is null", "L1", null);
  eff("override is a number", "L1", 5);
  eff("override is text", "L1", "fast");
  eff("unknown layer uses the first", "nope", { power: 10 });
  // addLayer vergibt eine zufällige Kennung und einen Zeitstempel – hier fest, damit die Datei gleich bleibt
  const fl = ll.addLayer({ name: "Füllen+Linie", mode: "fill+line", power: 60, speed: 900, interval: 0.15 });
  Object.assign(fl, { id: "L9", updated: 0, device: "", zStep: 0.5 });
  eff("fill and line layer", fl.id, { power: 55.5, speed: 1234.5, interval: 0.07 });

  assert.ok(cases.length >= 25, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/layerCutsRust.test.ts after a wanted change");
});
