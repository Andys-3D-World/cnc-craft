// Files read in Rust (src/importers/importRust.ts, readInRust): in the app DXF, PDF/AI, HPGL and G-code are read by Rust
// only, and its answer is used. The TypeScript reads only when Rust is missing, fails, or a number is missing in the
// answer (null – the TypeScript has NaN or ±Infinity there). Here a stand-in for Rust answers like the app would.
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Pfade ohne Endung wie unter Vite (dxfImport.ts importiert ./common, ./importRust …)
registerHooks({
  resolve(spec, ctx, next) {
    if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
      const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
      if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    // Sprachdateien (i18n.ts lädt sie ohne Import-Angabe)
    if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
    if (url.endsWith(".ts") && url.includes("/src/")) return {
      format: "module", shortCircuit: true,
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText
    };
    return next(url, ctx);
  }
});

let handler: (cmd: string, args: any) => Promise<unknown> = async () => { throw new Error("no handler"); };
const calls: string[] = [];
(globalThis as any).window = { __TAURI_INTERNALS__: { invoke: (cmd: string, args: any) => { calls.push(cmd); return handler(cmd, args); }, transformCallback: () => 0 } };

const rn = await import("../src/wasm/rustNow.ts");
assert.ok(await rn.loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm – npm test builds it");
const { parseDxf } = await import("../src/importers/dxfImport.ts");
const { parseHpgl, parseGcode } = await import("../src/importers/plotImport.ts");
const { dxfParse } = await import("../src/importers/dxfParse.ts");
const { hpglParse } = await import("../src/importers/plotParse.ts");
const { hasNull } = await import("../src/importers/importRust.ts");

const DXF = ["0", "SECTION", "2", "ENTITIES", "0", "LINE", "8", "0", "10", "0", "20", "0", "11", "10", "21", "5", "0", "CIRCLE", "10", "3", "20", "4", "40", "2", "0", "ENDSEC", "0", "EOF"].join("\n");

test("read in Rust: the answer from Rust is used, the TypeScript does not run", async () => {
  const fromTs = dxfParse(DXF);
  // Rust's answer, told apart by one more circle
  const rust = { ...fromTs, circles: [...fromTs.circles, { cx: 50, cy: 60, r: 7 }] };
  handler = async (cmd, args) => { assert.equal(cmd, "import_dxf"); assert.equal(args.text, DXF); return structuredClone(rust); };
  const res = await parseDxf(DXF);
  assert.equal(res.circles.length, fromTs.circles.length + 1);
  assert.deepEqual(res.circles.at(-1), { cx: 50, cy: 60, r: 7 });
  assert.equal(res.paths.length, fromTs.paths.length);

  handler = async () => ({ paths: [{ pts: [{ x: 1, y: 2 }, { x: 3, y: 4 }], closed: false }], circles: [], n: 9 });
  const h = await parseHpgl("PU0,0;PD40,0;");
  assert.equal(h.paths.length, 1);
  assert.match(h.info, /9/);
  const g = await parseGcode("G0 X0 Y0\nG1 X5 Y5\n");
  assert.deepEqual(g.paths[0].pts, [{ x: 1, y: 2 }, { x: 3, y: 4 }]);
});

test("read in Rust: when Rust fails or a number is missing, the TypeScript reads the file", async () => {
  const fromTs = dxfParse(DXF);
  handler = async () => { throw new Error("Rust not there"); };
  const a = await parseDxf(DXF);
  assert.deepEqual(a.paths, fromTs.paths);
  assert.deepEqual(a.circles, fromTs.circles);

  // NaN or ±Infinity arrive from Rust as null: then the window reads it (and keeps its NaN)
  handler = async () => ({ ...fromTs, circles: [{ cx: null, cy: 1, r: 2 }] });
  const b = await parseDxf(DXF);
  assert.deepEqual(b.circles, fromTs.circles);

  handler = async () => ({ paths: [{ pts: [{ x: null, y: 2 }], closed: false }], circles: [], n: 1 });
  const text = "PU0,0;PD40,0;";
  const h = await parseHpgl(text);
  assert.deepEqual(h.paths, hpglParse(text).paths);
});

test("read in Rust: binary DXF from Rust gives the same error as the TypeScript", async () => {
  handler = async () => ({ binary: true, paths: [], circles: [], texts: [], units: 0, counts: [], skipped: [] });
  await assert.rejects(parseDxf("AutoCAD Binary DXF\r\n\x1a\0"));
});

test("tracing an image in Rust: the image goes over once, then only the settings; Rust's answer is used", async () => {
  const { makeTracer } = await import("../src/importers/traceRust.ts");
  const { traceAll } = await import("../src/importers/traceCalc.ts");
  const W = 12, H = 9;
  const gray = new Float32Array(W * H).map((_, i) => (i % W >= 3 && i % W < 8 && Math.floor(i / W) >= 2 && Math.floor(i / W) < 7 ? 10 : 240));
  const o = { threshold: 128, invert: false, blur: 0, smooth: 1, minArea: 1, widthMm: 50, center: false };
  const seen: { cmd: string; args: any }[] = [];
  const fromRust = [{ pts: [{ x: 1, y: 1 }, { x: 2, y: 1 }, { x: 2, y: 2 }], closed: true }];
  handler = async (cmd, args) => {
    seen.push({ cmd, args });
    if (cmd === "trace_open") { assert.ok(args instanceof Uint8Array && args.length === 4 + new DataView(args.buffer).getUint32(0, true) + W * H * 4); return 5; }
    if (cmd === "trace_run") return { otsu: 125, paths: fromRust };
    if (cmd === "trace_close") return null;
    throw new Error("unknown " + cmd);
  };
  const tr = makeTracer(gray, W, H);
  assert.deepEqual(await tr.run(o), fromRust);
  assert.deepEqual(await tr.run({ ...o, blur: 2 }), fromRust);
  const runs = seen.filter(s => s.cmd === "trace_run");
  assert.equal(seen.filter(s => s.cmd === "trace_open").length, 1, "the image went over once");
  assert.deepEqual(runs.map(r => [r.args.id, r.args.opts.blur, r.args.opts.w, r.args.opts.h, "minArea" in r.args.opts, "widthMm" in r.args.opts]), [[5, 0, W, H, true, false], [5, 2, W, H, true, false]]);
  tr.close();
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(seen.filter(s => s.cmd === "trace_close").map(s => s.args.id), [5]);
  assert.deepEqual(await tr.run(o), traceAll(gray, W, H, o), "after closing the window traces itself");

  // Rust cannot open the image, or stops on the way, or a number is missing: the window traces
  handler = async () => { throw new Error("no Rust"); };
  assert.deepEqual(await makeTracer(gray, W, H).run(o), traceAll(gray, W, H, o));
  let n = 0;
  handler = async (cmd) => cmd === "trace_open" ? 1 : cmd === "trace_run" && ++n > 1 ? Promise.reject(new Error("gone")) : { otsu: 1, paths: fromRust };
  const t2 = makeTracer(gray, W, H);
  assert.deepEqual(await t2.run(o), fromRust);
  assert.deepEqual(await t2.run(o), traceAll(gray, W, H, o));
  handler = async (cmd) => cmd === "trace_open" ? 1 : { otsu: 1, paths: [{ pts: [{ x: null, y: 1 }], closed: true }] };
  assert.deepEqual(await makeTracer(gray, W, H).run(o), traceAll(gray, W, H, o));
});

test("hasNull finds null anywhere and nothing else", () => {
  assert.equal(hasNull({ a: [1, { b: [2, null] }] }), true);
  assert.equal(hasNull(null), true);
  assert.equal(hasNull({ a: [1, 2, { c: "x", d: undefined, e: NaN }] }), false);
  assert.equal(hasNull([]), false);
});
