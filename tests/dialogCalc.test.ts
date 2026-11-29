// Generator dialogs calculated in Rust (src/dialogCalc.ts): in the app every change goes to Rust and its answer is shown
// and inserted. Only one calculation at a time; changes during a calculation are merged into one; OK (settle) waits for
// the result of the latest settings. When Rust fails or a number is missing, the window calculates.
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

registerHooks({
  resolve(spec, ctx, next) {
    if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
      const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
      if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    if (url.endsWith(".ts") && url.includes("/src/")) return {
      format: "module", shortCircuit: true,
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText
    };
    return next(url, ctx);
  }
});

let handler: (cmd: string, args: any) => Promise<unknown> = async () => { throw new Error("no handler"); };
(globalThis as any).window = { __TAURI_INTERNALS__: { invoke: (cmd: string, args: any) => handler(cmd, args), transformCallback: () => 0 } };
const { dialogCalc } = await import("../src/dialogCalc.ts");

type O = { n: number };
const tsCalc = (o: O) => ({ v: o.n * 10, by: "ts" });
const wait = (ms: number) => new Promise(r => setTimeout(r, ms));

test("dialog in Rust: one calculation at a time, only the newest is shown, OK waits for it", async () => {
  const asked: number[] = [];
  handler = async (cmd, args) => { assert.equal(cmd, "x_check"); asked.push(args.o.n); await wait(5); return { v: args.o.n * 10, by: "rust" }; };
  const shown: [number, string][] = [];
  const c = dialogCalc<O, { v: number; by: string }>("x_check", o => ({ o }), tsCalc, (r, o) => shown.push([o.n, r.by]));
  // changes in the same moment: one calculation
  c.request({ n: 1 });
  c.request({ n: 2 });
  c.request({ n: 3 });
  let got = await c.settle();
  assert.deepEqual(got, { r: { v: 30, by: "rust" }, o: { n: 3 } });
  assert.deepEqual(asked, [3]);
  assert.deepEqual(shown, [[3, "rust"]]);
  // changes while Rust calculates: merged into one after it, the result in between is not shown
  c.request({ n: 11 });
  await wait(1);
  c.request({ n: 12 });
  c.request({ n: 13 });
  got = await c.settle();
  assert.deepEqual(got?.o, { n: 13 });
  assert.deepEqual(asked, [3, 11, 13]);
  assert.deepEqual(shown, [[3, "rust"], [13, "rust"]]);
  c.request({ n: 3 });
  await c.settle();
  assert.deepEqual(asked, [3, 11, 13, 3]);
  shown.length = 1;
  // the same settings again: shown again, nothing calculated
  c.request({ n: 3 });
  assert.deepEqual(asked, [3, 11, 13, 3]);
  assert.equal(shown.length, 2);
  assert.deepEqual(c.last, { v: 30, by: "rust" });
  // closed: late answers are not shown any more
  c.request({ n: 4 });
  c.close();
  await wait(20);
  assert.equal(shown.length, 2);
  assert.equal(await c.settle(), null);
});

test("dialog in Rust: invalid settings (drop) – a late answer is not shown and OK gets nothing", async () => {
  handler = async (_cmd, args) => { await wait(5); return { v: args.o.n, by: "rust" }; };
  const shown: number[] = [];
  const c = dialogCalc<O, { v: number; by: string }>("x_check", o => ({ o }), tsCalc, r => shown.push(r.v));
  c.request({ n: 1 });
  await wait(1);
  c.drop();
  assert.equal(await c.settle(), null);
  await wait(10);
  assert.deepEqual(shown, [], "the answer for the old settings came after drop – not shown");
  c.request({ n: 2 });
  assert.equal((await c.settle())?.r.v, 2);
  assert.deepEqual(shown, [2]);
});

test("dialog in Rust: when Rust fails or a number is missing, the window calculates", async () => {
  handler = async () => { throw new Error("no Rust"); };
  const shown: string[] = [];
  const c = dialogCalc<O, { v: number; by: string }>("x_check", o => ({ o }), tsCalc, r => shown.push(r.by));
  c.request({ n: 1 });
  assert.deepEqual((await c.settle())?.r, { v: 10, by: "ts" });
  // after a failure the window keeps calculating for this dialog
  let calls = 0;
  handler = async () => { calls++; return { v: 0, by: "rust" }; };
  c.request({ n: 2 });
  assert.deepEqual((await c.settle())?.r, { v: 20, by: "ts" });
  assert.equal(calls, 0);

  handler = async () => ({ v: null, by: "rust" });
  const d = dialogCalc<O, { v: number; by: string }>("x_check", o => ({ o }), tsCalc, () => {});
  d.request({ n: 5 });
  assert.deepEqual((await d.settle())?.r, { v: 50, by: "ts" });
});

test("dialog in Rust: usable decides which nulls are allowed (fields of drawn shapes may be null)", async () => {
  handler = async () => ({ v: 1, by: "rust", shape: { layer: null } });
  type R = { v: number; by: string; shape?: { layer: string | null } };
  const strict = dialogCalc<O, R>("x_check", o => ({ o }), tsCalc, () => {});
  strict.request({ n: 2 });
  assert.equal((await strict.settle())?.r.by, "ts", "without usable any null means: the window calculates");
  const loose = dialogCalc<O, R>("x_check", o => ({ o }), tsCalc, () => {}, { usable: r => typeof r.v === "number" });
  loose.request({ n: 2 });
  assert.equal((await loose.settle())?.r.by, "rust");
  handler = async () => ({ v: null, by: "rust" });
  loose.request({ n: 3 });
  assert.equal((await loose.settle())?.r.by, "ts", "usable says no: the window calculates");
});

test("dialog in Rust: a calculation that throws leaves nothing to insert, the next change works again", async () => {
  handler = async (_cmd, args) => { if (args.o.n < 0) throw new Error("bad"); return { v: args.o.n, by: "rust" }; };
  const bad = (o: O) => { if (o.n < 0) throw new Error("bad in the window too"); return { v: o.n, by: "ts" }; };
  const shown: number[] = [];
  const c = dialogCalc<O, { v: number; by: string }>("x_check", o => ({ o }), bad, r => shown.push(r.v));
  c.request({ n: 7 });
  assert.equal((await c.settle())?.r.v, 7);
  const err = console.error; console.error = () => {};
  c.request({ n: -1 });
  const none = await c.settle();
  console.error = err;
  assert.equal(none, null, "no stale result for OK");
  c.request({ n: 8 });
  assert.equal((await c.settle())?.r.by, "ts", "Rust failed once – the window calculates from then on");
  assert.deepEqual(shown, [7, 8]);
});
