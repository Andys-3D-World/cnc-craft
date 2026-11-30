// Lathe simulation: TypeScript (src/lathe/latheSim.ts) and Rust (src-tauri/src/lathesim.rs) must give the same material
// after every move (outside shape and bore, also when jumping back and forth), the same warnings for rapids into the part,
// the same meshes of the turned part (whole and cut open) and the same path lines – bit for bit. Programs from the
// lathe planner in every X mode, presets, foreign programs with rapids through the part, drilling. Job and summary as in
// the app (src/lathe/latheSimRust.ts). Pinned in fixtures/lathesim-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test lathesim
import "./rustGen.ts"; // loads the WebAssembly (G-code is read for the simulation only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { LatheReplay, movesFromProgram, partMeshes, planMoves, type TurnMove, type TurnStock } from "../src/lathe/latheSim.ts";
import { DEFAULT_LATHE_TOOLS as T, latheGcode, planLathe, type LatheJob, type LatheOp, type Pt } from "../src/lathe/turn.ts";
import { parseGcodeProgram, MOVE_RAPID } from "../src/sim/gcodeParser.ts";
import { latheSimJob, latheSimSummary } from "../src/lathe/latheSimRust.ts";

const file = new URL("./fixtures/lathesim-cases.json.gz", import.meta.url);
const OPS: LatheOp[] = [{ kind: "face", on: true, tool: "l1" }, { kind: "rough", on: true, tool: "l1" }, { kind: "finish", on: true, tool: "l2" }, { kind: "drill", on: true, tool: "l4", depth: 12 }, { kind: "groove", on: true, tool: "l3", z: -28, width: 4, d: 14 }];
const JOB: LatheJob = { stockD: 30, faceAllow: 1, stickOut: 60, margin: 3, allowX: 0.2, allowZ: 0.05, vc: 90, maxRpm: 1500, safeX: 3, safeZ: 5, clear: 0.5, tailOn: false, tailD: 8, tailZ: 0, ops: OPS };
const PROFILES: Pt[][][] = [
  [[{ z: 0, r: 0 }, { z: 0, r: 6 }, { z: -15, r: 6 }, { z: -15, r: 10 }, { z: -30, r: 10 }, { z: -40, r: 13 }]],
  [[{ z: 0, r: 0 }, { z: 0, r: 4 }, { z: -8, r: 9 }, { z: -20, r: 9 }, { z: -24, r: 12 }, { z: -45, r: 12 }]],
  [[{ z: 0, r: 0 }, { z: 0, r: 14 }, { z: -50, r: 14 }]],
];
const STOCK: TurnStock = { R: 15, front: 1, stickOut: 60 };

const scenes: { name: string; mv: TurnMove[]; stock: TurnStock; side: -1 | 1 }[] = [];
test("lathe simulation: pinned result for Rust (lathesim-cases.json.gz)", () => {
  const cases: unknown[] = [];
  const add = (name: string, mv: TurnMove[], stock: TurnStock, side: -1 | 1) => {
    scenes.push({ name, mv, stock, side });
    const n = mv.length, targets: [number, number][] = [[-1, 0], [0, 0], [3, 0.5], [Math.floor(n / 2), 0.25], [n - 1, 0.9], [n, 0], [121, 0.3], [5, 0], [n + 5, 0.5]];
    const job = latheSimJob(mv, stock, side, targets);
    const want = latheSimSummary(new LatheReplay(mv, stock), mv, stock, side, targets);
    cases.push({ name, job, want });
  };
  PROFILES.forEach((prof, pi) => {
    const plan = planLathe({ job: JOB, tools: T, profile: prof });
    add(`plan ${pi}`, planMoves(plan, { job: JOB }), STOCK, 1);
    for (const [xMode, xSign, k] of [["radius", 1, 1], ["radius", -1, -1], ["g7", 1, 2], ["g7", -1, -2]] as const) {
      const p = parseGcodeProgram(latheGcode(plan, JOB, { xMode, xSign, spindle: "auto", dir: "M3" }, (key, v) => key + (v?.n ? ` mit T${v.n} ${v.name}` : "")).split("\n"));
      add(`plan ${pi} ${xMode} ${xSign}`, movesFromProgram(p, k, T, MOVE_RAPID), STOCK, xSign < 0 ? -1 : 1);
    }
  });
  // foreign programs: rapids through the part, a drill rapid into solid material, unknown tools
  const foreign = [
    ["G21", "G90", "M3 S500", "G0 Z5 (T1)", "G0 X20", "G0 Z-10", "G0 X5", "G1 Z-20 F50", "M30"],
    ["G21", "G90", "T4", "G0 X0 Z5", "G0 Z-3", "G1 Z-12 F30", "G0 Z5", "T1", "G0 X16 Z2", "G1 Z-30 F80", "G0 X8 Z-30", "G0 Z5"],
    ["G21", "G90", "T0301", "G0 X12 Z5", "G1 Z-20 F40", "G0 X12 Z-25", "G0 X2", "G1 Z-35"],
    ["G21", "G90", "T99", "G0 X10 Z1", "G1 Z-10 F50"],
    ["G21", "G90", "G0 X10 Z1", "G1 Z-10 F50"],
  ];
  foreign.forEach((lines, i) => add(`foreign ${i}`, movesFromProgram(parseGcodeProgram(lines), 1, T, MOVE_RAPID), { R: 15, front: 1, stickOut: 40 }, 1));
  // edge cases: a move far left of the stock, drill rapids just outside the surface and off the axis, more than 100 warnings,
  // rapids that only graze the part
  add("far left", movesFromProgram(parseGcodeProgram(["G21", "G90", "T1", "G0 X20 Z5", "G0 Z-40", "G1 X12 F50", "G1 Z-30", "G0 X20"]), 1, T, MOVE_RAPID), { R: 15, front: 1, stickOut: 10 }, 1);
  add("drill near surface", movesFromProgram(parseGcodeProgram(["G21", "G90", "T4", "G0 X20 Z5", "G0 X16", "G0 Z-20", "G0 X2 Z5", "G1 Z-10 F30", "G0 Z5", "G0 X0", "G1 Z-8"]), 1, T, MOVE_RAPID), STOCK, 1);
  const many = ["G21", "G90", "T1", "G0 X20 Z5"];
  for (let i = 0; i < 130; i++) many.push(`G0 X${14 - (i % 5)} Z${-2 - i * 0.3}`, "G0 X20");
  add("over 100 warnings", movesFromProgram(parseGcodeProgram(many), 1, T, MOVE_RAPID), STOCK, 1);
  add("grazing rapids", movesFromProgram(parseGcodeProgram(["G21", "G90", "T1", "G0 X20 Z5", "G0 X15.3 Z1.2", "G0 X14.6 Z0.6", "G0 X20 Z5", "G0 X16 Z-10", "G0 X15.2 Z-10.4", "G0 X20"]), 1, T, MOVE_RAPID), STOCK, 1);
  add("empty", [], STOCK, 1);
  add("thin stock", movesFromProgram(parseGcodeProgram(foreign[1]), 1, T, MOVE_RAPID), { R: 4, front: 0, stickOut: 10 }, -1);
  assert.ok(cases.length >= 20 && (cases as any[]).some(c => c.want.warnings.length));
  const text = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(text, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), text, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});

// The lathe view simulates in Rust (lathesim.rs in WebAssembly, a session in src-wasm/lib.rs): every frame must be the
// window's, bit for bit – the warnings too.
const wasm = new URL("../public/wasm/cnc_core.wasm", import.meta.url);
test("lathe simulation in the window from Rust: the very same meshes", { skip: !existsSync(wasm) && "public/wasm/cnc_core.wasm not built" }, async () => {
  const rn = await import("../src/wasm/rustNow.ts");
  assert.ok(await rn.loadRustNow(readFileSync(wasm)));
  const bits = (a: ArrayBufferView) => Buffer.from(a.buffer, a.byteOffset, a.byteLength).toString("base64");
  const same = (a: { data: Float32Array; index: Uint32Array }, b: { data: Float32Array; index: Uint32Array }, at: string) => {
    assert.equal(bits(Float32Array.from(a.data, x => x + 0)), bits(Float32Array.from(b.data, x => x + 0)), at + " data");
    assert.equal(bits(a.index), bits(b.index), at + " index");
  };
  assert.ok(scenes.length >= 20);
  let frames = 0;
  for (const sc of scenes) {
    const owner = {}, ts = new LatheReplay(sc.mv, sc.stock);
    const o = rn.latheOpen(owner, latheSimJob(sc.mv, sc.stock, sc.side));
    assert.ok(o, "opened " + sc.name);
    assert.deepEqual(o!.warnings, ts.warnings, "warnings " + sc.name);
    assert.deepEqual(o!.grid, { z0: ts.g.z0, h: ts.g.h, n: ts.g.n }, "grid " + sc.name);
    const n = sc.mv.length;
    for (const [i, f] of [[-1, 0], [0, 0], [3, 0.5], [Math.floor(n / 2), 0.25], [n - 1, 0.9], [n, 0], [2, 0.7], [n + 5, 0.5]] as [number, number][]) {
      for (const cut of [false, true]) {
        const r = rn.latheFrame(owner, i < 0 ? n : i, i < 0 ? 0 : f, cut);
        ts.setTarget(i < 0 ? n : i, i < 0 ? 0 : f);
        const w = partMeshes(ts, sc.stock.R, cut);
        assert.ok(r, `frame ${sc.name} ${i}`);
        same(r!.raw, w.raw, `${sc.name} ${i} ${cut} raw`); same(r!.done, w.done, `${sc.name} ${i} ${cut} done`); same(r!.face, w.face, `${sc.name} ${i} ${cut} face`);
        frames++;
      }
    }
    // another view takes the session: this owner gets nothing until it opens again
    const other = {};
    assert.ok(rn.latheOpen(other, latheSimJob(sc.mv, sc.stock, sc.side)));
    assert.equal(rn.latheFrame(owner, 0, 0, false), null, "not the owner any more " + sc.name);
    rn.latheClose(other);
    assert.equal(rn.latheFrame(other, 0, 0, false), null, "closed " + sc.name);
  }
  assert.ok(frames > 300, "frames " + frames);
});
