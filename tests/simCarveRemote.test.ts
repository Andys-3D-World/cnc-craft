// Live material removal computed in Rust (src/sim/simCarveRemote.ts): the window opens a session, asks for steps and
// copies the changed 64 × 64 tiles into its raster. Here a stand-in for Rust answers in the same byte format (it carves
// with the TypeScript LiveCarve itself, which gives the same raster as simcarve.rs – see simCarveRust.test.ts); at the end
// the window's raster must be exactly the one carved in one go. If Rust does not answer, the window carves itself.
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
const { carveInRust } = await import("../src/sim/simCarveRemote.ts");

const tool = (type: string, diameter: number, more: any = {}) => ({ type, diameter, shankDia: diameter, fluteLen: 3 * diameter, length: 38, flutes: 2, helix: "up", angle: 0, tipDia: 0, cornerR: 0, ...more });
const lines = ["G21", "G90", "M3", "G0 Z3", "G0 X0 Y0", "G1 Z-1.5 F300", "G1 X60 F800", "G1 Y40", "G1 X0", "G1 Y0", "G1 Z-3", "G2 X30 Y20 I15 J10",
  "G0 Z5", "G0 X80 Y10", "G1 Z-2", "G1 X140 Y50", "G1 X80 Y50", "G0 Z5", "M5"];
const p = parseGcodeProgram(lines);
const o = { tools: [tool("endmill", 3)], thickness: 6 };

/** Rust-Stand-in: rechnet mit einem eigenen LiveCarve (wie session_step: Ziel, Zeitgrenze, geänderte Kacheln) */
function fakeRust(budgetMs = 2) {
  const sessions = new Map<number, any>();
  let next = 1;
  return async (cmd: string, args: any) => {
    if (cmd === "live_carve_open") {
      const s = LiveCarve.create(p, o)!;
      s.chunkTouched.clear();
      const id = next++;
      sessions.set(id, s);
      return { id, info: { nx: s.nx, ny: s.ny, x0: s.x0, y0: s.y0, cell: s.cell, T: s.T } };
    }
    if (cmd === "live_carve_close") { sessions.delete(args.id); return null; }
    if (cmd !== "live_carve_step") throw new Error("unknown " + cmd);
    const s = sessions.get(args.id);
    if (!s) throw new Error("no such session");
    s.setTarget(args.i, args.u);
    s.advance(budgetMs);
    const keys = s.allTouched ? allChunks(s) : [...s.chunkTouched].sort((a: number, b: number) => (a >>> 16) - (b >>> 16) || (a & 65535) - (b & 65535));
    s.chunkTouched.clear(); s.allTouched = false;
    const head = new TextEncoder().encode(JSON.stringify({ at: [s.busy ? -1 : args.i, 0], busy: s.busy, chunks: keys, warnings: s.warnings.length ? s.warnings : null }));
    const vals: number[] = [];
    for (const key of keys) {
      const ci = key & 65535, cj = key >>> 16;
      for (let j = cj * 64; j < Math.min(s.ny, cj * 64 + 64); j++) for (let i = ci * 64; i < Math.min(s.nx, ci * 64 + 64); i++) vals.push(s.h[j * s.nx + i]);
    }
    const out = new Uint8Array(4 + head.length + vals.length * 4);
    new DataView(out.buffer).setUint32(0, head.length, true);
    out.set(head, 4);
    const dv = new DataView(out.buffer);
    vals.forEach((v, k) => dv.setFloat32(4 + head.length + k * 4, v, true));
    return out.buffer;
  };
}
function allChunks(s: any): number[] {
  const out: number[] = [];
  for (let cj = 0; cj < Math.ceil(s.ny / 64); cj++) for (let ci = 0; ci < Math.ceil(s.nx / 64); ci++) out.push(cj * 65536 + ci);
  return out;
}
const tick = () => new Promise(r => setTimeout(r, 0));
async function frames(c: any, max = 5000) {
  for (let f = 0; f < max && c.busy; f++) { c.advance(8); await tick(); }
}

test("carving in Rust: the window's raster ends up the same as carved in one go", async () => {
  handler = fakeRust();
  const whole = LiveCarve.create(p, o)!;
  whole.setTarget(p.n, 0);
  while (whole.busy) whole.advance(1e9);

  const c = LiveCarve.create(p, o)!;
  carveInRust(c, p, o);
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

test("carving in Rust: when Rust is missing or stops, the window carves itself", async () => {
  const whole = LiveCarve.create(p, o)!;
  whole.setTarget(p.n, 0);
  while (whole.busy) whole.advance(1e9);

  handler = async () => { throw new Error("Rust not there"); };
  const a = LiveCarve.create(p, o)!;
  carveInRust(a, p, o);
  a.setTarget(p.n, 0);
  await frames(a);
  assert.equal(a.remote, null, "the window carves itself");
  assert.deepEqual(Array.from(a.h), Array.from(whole.h));

  // Rust answers the opening, then stops in the middle: the window starts over by itself
  const rust = fakeRust(0.01);
  let steps = 0;
  handler = async (cmd, args) => { if (cmd === "live_carve_step" && ++steps > 3) throw new Error("gone"); return rust(cmd, args); };
  const b = LiveCarve.create(p, o)!;
  carveInRust(b, p, o);
  b.setTarget(p.n, 0);
  await frames(b);
  assert.equal(b.remote, null);
  assert.deepEqual(Array.from(b.h), Array.from(whole.h));

  // an answer that cannot be read (wrong length): the drawing loop goes on, the window carves itself
  const good = fakeRust();
  let n = 0;
  handler = async (cmd, args) => { const r: any = await good(cmd, args); return cmd === "live_carve_step" && ++n === 2 ? r.slice(0, 7) : r; };
  const d = LiveCarve.create(p, o)!;
  carveInRust(d, p, o);
  d.setTarget(p.n, 0);
  await frames(d);
  assert.equal(d.remote, null);
  assert.deepEqual(Array.from(d.h), Array.from(whole.h));
});
