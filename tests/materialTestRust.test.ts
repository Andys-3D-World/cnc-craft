// Laser material test grid: TypeScript (testShapes in src/editor/materialTest.ts, with materialGrid.ts and the single-line
// font) and Rust (material_test in src-tauri/src/testcard.rs) must make the same cells and label lines. This test pins the
// TypeScript answers in tests/fixtures/materialtest-cases.json.gz; `cargo test same_material_test` runs them in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/materialTestRust.test.ts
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

await import("./svgFontShim.ts");
// the single-line font is only laid out by Rust (WebAssembly) – npm test builds the file first
const rnSL = await import("../src/wasm/rustNow.ts");
assert.ok(await rnSL.loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm");
const { testShapes } = await import("../src/editor/materialTest.ts");
const file = new URL("./fixtures/materialtest-cases.json.gz", import.meta.url);

const DEF = { mode: "fill", rowVar: "speed", cols: 10, pMin: 10, pMax: 100, rows: 8, rMin: 1000, rMax: 6000, speed: 3000, interval: 0.1, passes: 1,
  cell: 10, gap: 2, labels: true, textH: 3, labelPower: 20, labelSpeed: 2000 };

test("material test grid: pinned result for Rust (materialtest-cases.json.gz)", async () => {
  const cases: { name: string; o: unknown; want: unknown }[] = [];
  const add = async (name: string, over: Record<string, unknown>) => {
    const o = { ...DEF, ...over } as any;
    cases.push({ name, o, want: JSON.parse(JSON.stringify(await testShapes(o))) });
  };
  await add("defaults", {});
  await add("lines, speed rows", { mode: "line", cols: 5, rows: 4, rMin: 100, rMax: 1200, pMin: 20, pMax: 100 });
  await add("interval rows", { rowVar: "interval", rMin: 0.05, rMax: 0.3, speed: 2500, cols: 6, rows: 6 });
  await add("small cells turn the power labels", { cell: 5, textH: 3, cols: 8, rows: 3 });
  await add("big text", { textH: 8, cell: 25, cols: 3, rows: 2 });
  await add("no labels", { labels: false });
  await add("one by one", { cols: 1, rows: 1 });
  await add("biggest grid", { cols: 30, rows: 30, cell: 3, gap: 0.5, textH: 1 });
  await add("falling values", { pMin: 90, pMax: 15, rMin: 5000, rMax: 800 });
  await add("odd steps", { pMin: 7.33, pMax: 93.17, rMin: 1234.5, rMax: 4321.25, cols: 7, rows: 7, gap: 0 });
  await add("interval odd steps", { rowVar: "interval", rMin: 0.013, rMax: 0.287, speed: 1777.5, cols: 4, rows: 9 });
  await add("tiny text", { textH: 0.5, cell: 1, gap: 0.2, cols: 4, rows: 4 });
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/materialTestRust.test.ts after a wanted change");
});
