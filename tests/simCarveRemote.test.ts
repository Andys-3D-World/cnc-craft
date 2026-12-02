// Live material removal computed in Rust in the app (src/sim/simCarveRemote.ts, RustCarve): the window opens a session,
// asks for steps and copies the changed 64 × 64 tiles into its raster. Here the app is played: its commands go to the
// same Rust session inside the WebAssembly. The raster must be the one carved in one go; if Rust does not answer, nothing
// is carved and nothing hangs (the window has no carving of its own any more).
import "./rustGen.ts"; // loads the WebAssembly (G-code is read for the simulation only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Pfade ohne Endung wie unter Vite (simCarveRemote.ts importiert ../importers/importRust)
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

// ---- Stand-in für Rust: dieselben Befehle und dasselbe Antwortformat wie simcarve.rs ----
type Handler = (cmd: string, args: any) => Promise<unknown>;
let handler: Handler = async () => { throw new Error("no handler"); };
const G = globalThis as any;
G.window = { __TAURI_INTERNALS__: { invoke: (cmd: string, args: any) => handler(cmd, args), transformCallback: () => 0 } };

const { parseGcodeProgram } = await import("../src/sim/gcodeParser.ts");
const { LiveCarve } = await import("../src/sim/simCarve.ts");
const { rustNow, rustNowBin, rustNowRaw } = await import("../src/wasm/rustNow.ts");

const tool = (type: string, diameter: number, more: any = {}) => ({ type, diameter, shankDia: diameter, fluteLen: 3 * diameter, length: 38, flutes: 2, helix: "up", angle: 0, tipDia: 0, cornerR: 0, ...more });
const lines = ["G21", "G90", "M3", "G0 Z3", "G0 X0 Y0", "G1 Z-1.5 F300", "G1 X60 F800", "G1 Y40", "G1 X0", "G1 Y0", "G1 Z-3", "G2 X30 Y20 I15 J10",
  "G0 Z5", "G0 X80 Y10", "G1 Z-2", "G1 X140 Y50", "G1 X80 Y50", "G0 Z5", "M5"];
const p = parseGcodeProgram(lines);
const o = { tools: [tool("endmill", 3)], thickness: 6 };

/** die App nachgespielt: live_carve_open / _step / _close gehen an dieselbe Rust-Sitzung im WebAssembly */
function fakeRust(budgetMs = 2) {
  return async (cmd: string, args: any) => {
    if (cmd === "live_carve_open") return rustNowRaw("live_carve_open", args as Uint8Array);
    if (cmd === "live_carve_close") { rustNow("live_carve_close", { id: args.id }); return null; }
    if (cmd !== "live_carve_step") throw new Error("unknown " + cmd);
    const r = rustNowBin("live_carve_step", new TextEncoder().encode(JSON.stringify({ id: args.id, i: args.i, u: args.u, ms: budgetMs })));
    if (!r) throw new Error("no such session");
    const head = new TextEncoder().encode(JSON.stringify(r.head));
    const out = new Uint8Array(4 + head.length + r.body.byteLength);
    new DataView(out.buffer).setUint32(0, head.length, true);
    out.set(head, 4);
    out.set(new Uint8Array(r.body), 4 + head.length);
    return out.buffer;
  };
}
const tick = () => new Promise(r => setTimeout(r, 0));
async function frames(c: any, max = 20000) {
  for (let f = 0; f < max && c.busy; f++) { c.advance(8); await tick(); }
}
/** zum Vergleich: dasselbe Programm in einem Zug, in kleinen Schritten über die nachgespielte App */
async function inOneGo() {
  handler = fakeRust(1000);
  const whole = LiveCarve.create(p, o)!;
  whole.setTarget(p.n, 0);
  await frames(whole);
  assert.equal(whole.busy, false);
  return whole;
}

test("carving in Rust (app): the window's raster ends up the same as carved in one go, also after going back", async () => {
  const whole = await inOneGo();
  assert.ok(whole.h.some(v => v < 0), "something is carved");
  handler = fakeRust();
  const c = LiveCarve.create(p, o)!;
  assert.ok(c.remote, "Rust takes over at once (opening)");
  c.setTarget(p.n, 0);
  await frames(c);
  assert.equal(c.busy, false, "done");
  assert.ok(c.remote, "still carved by Rust");
  assert.deepEqual(Array.from(c.h), Array.from(whole.h));
  assert.deepEqual(c.warnings, whole.warnings);
  assert.equal(c.progress, 1);

  // back to the start and forward again (Rust starts over): still the same
  c.setTarget(0, 0);
  await frames(c);
  c.setTarget(p.n - 1, 1);
  await frames(c);
  assert.equal(c.busy, false);
  assert.deepEqual(Array.from(c.h), Array.from(whole.h));
});

test("carving in Rust (app): when Rust is missing, stops or answers nonsense, nothing is carved and nothing hangs", async () => {
  const empty = (c: LiveCarve) => c.h.every(v => v === 0);
  handler = async () => { throw new Error("Rust not there"); };
  const a = LiveCarve.create(p, o)!;
  a.setTarget(p.n, 0);
  await frames(a);
  assert.equal(a.remote, null);
  assert.equal(a.busy, false, "not stuck at „material is being calculated“");
  assert.ok(empty(a));

  // Rust answers the opening, then stops in the middle
  const rust = fakeRust(0.01);
  let steps = 0;
  handler = async (cmd, args) => { if (cmd === "live_carve_step" && ++steps > 3) throw new Error("gone"); return rust(cmd, args); };
  const b = LiveCarve.create(p, o)!;
  b.setTarget(p.n, 0);
  await frames(b);
  assert.equal(b.remote, null);
  assert.equal(b.busy, false);
  assert.ok(empty(b));

  // an answer that cannot be read (wrong length): the drawing loop goes on
  const good = fakeRust();
  let n = 0;
  handler = async (cmd, args) => { const r: any = await good(cmd, args); return cmd === "live_carve_step" && ++n === 2 ? r.slice(0, 7) : r; };
  const d = LiveCarve.create(p, o)!;
  d.setTarget(p.n, 0);
  await frames(d);
  assert.equal(d.remote, null);
  assert.equal(d.busy, false);
});

test("carving in Rust (app): Rust keeps carving between frames while it is behind, a few answers at most on stock", async () => {
  const whole = await inOneGo();
  const inner = fakeRust(0.01);   // tiny steps: many answers needed
  let steps = 0;
  handler = async (cmd: string, args: any) => { if (cmd === "live_carve_step") steps++; return inner(cmd, args); };
  const c = LiveCarve.create(p, o)!;
  for (let k = 0; k < 20 && !c.remote?.constructor.name.includes("Rust"); k++) await tick();
  c.setTarget(p.n, 0);
  c.advance(8);                    // one frame asks once …
  for (let k = 0; k < 50; k++) await tick();
  const between = steps;
  assert.ok(between >= 3, `Rust went on without frames (${between} steps)`);
  assert.ok(between <= 4 + 1, `no more than a few answers on stock (${between})`);
  await frames(c);                 // the frames take the stock and the rest
  assert.equal(c.busy, false);
  assert.deepEqual(Array.from(c.h), Array.from(whole.h), "same raster as in one go");
});
