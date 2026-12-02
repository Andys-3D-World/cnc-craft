// Lathe window, 2D preview: the material after the first n moves comes from Rust (lathe.rs material_state, WebAssembly
// "lathe_state"), also when it goes on from an earlier state. Pinned in fixtures/lathestate-cases.json.gz: the result of
// the former window code (sweep in turn.ts, removed 2.12.2026) – material as a SHA-256 over its bits, drill and tip.
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { createHash } from "node:crypto";
import { rustNow } from "../src/wasm/rustNow.ts";
import { DEFAULT_LATHE_TOOLS as T, type LatheJob, type LatheOp, type Pt } from "../src/lathe/turn.ts";
import { latheToolForRust } from "../src/lathe/latheRust.ts";
import { planLathe } from "./latheHelp.ts";

const pinned: any[] = JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/lathestate-cases.json.gz", import.meta.url))).toString());
const ops = (o: any): LatheOp[] => ([["face", "l1"], ["rough", "l1"], ["finish", "l2"], ["drill", "l4"], ["groove", "l3"], ["part", "l3"]] as any[]).map(([kind, tool]) => ({ kind, tool, on: kind in o, ...(o[kind] || {}) }));
const JOB = (o: any, x: Partial<LatheJob> = {}): LatheJob => ({ stockD: 30, faceAllow: 1, stickOut: 60, margin: 3, allowX: 0.2, allowZ: 0.05, vc: 90, maxRpm: 1500, safeX: 3, safeZ: 5, clear: 0.5, tailOn: false, tailD: 8, tailZ: 0, ops: ops(o), ...x } as any);
const SHAFT: Pt[][] = [[{ z: 0, r: 0 }, { z: 0, r: 6 }, { z: -15, r: 6 }, { z: -15, r: 10 }, { z: -30, r: 10 }, { z: -40, r: 13 }]];
const bits = (s: ArrayLike<number>) => createHash("sha256").update(Buffer.from(Float64Array.from(s, v => Number.isFinite(v) ? v + 0 : NaN).buffer)).digest("hex");

test("lathe dialog material from Rust = the former window result, also in two halves", () => {
  let k = 0;
  for (const [j, prof] of [[JOB({ face: {}, rough: {}, finish: {} }), SHAFT], [JOB({ face: {}, rough: {}, finish: {}, drill: { depth: 12 }, groove: { z: -28, width: 5, d: 14 }, part: {} }), SHAFT], [JOB({ face: {}, rough: { tool: "l2" }, finish: {} }, { stockD: 40 }), SHAFT]] as [LatheJob, Pt[][]][]) {
    const plan = planLathe({ job: j, tools: T, profile: prof });
    const total = plan.runs.reduce((n, r) => n + r.moves.length, 0);
    for (const n of [0, 1, 5, Math.floor(total / 3), Math.floor(total / 2), total - 1, total]) {
      const want = pinned[k++];
      assert.deepEqual([want.n, want.total, want.grid, want.stock], [n, total, plan.grid, bits(plan.stock)], `case ${k}: the plan changed`);
      const job = (from: number, to: number, s: ArrayLike<number>, d: number[]) => ({ z0: plan.grid.z0, h: plan.grid.h, n: plan.grid.n, s: Array.from(s, v => Number.isFinite(v) ? v : null), drill: d, from, to, startZ: j.faceAllow + j.safeZ, startR: j.stockD / 2 + j.safeX, runs: plan.runs.map(r => ({ tool: latheToolForRust(r.tool), moves: r.moves.map(m => ({ rapid: m.rapid, z: m.z, r: m.r })) })) });
      const mat = (s: (number | null)[]) => s.map(v => v ?? NaN);
      // in one go
      const all = rustNow<any>("lathe_state", { job: job(0, n, plan.stock, [0, 0]) });
      assert.equal(bits(mat(all.s)), want.s, `n=${n}`);
      assert.deepEqual(all.drill, want.drill); assert.deepEqual(all.tip, want.tip);
      // in two halves (like the cache in the window)
      const a = rustNow<any>("lathe_state", { job: job(0, Math.floor(n / 2), plan.stock, [0, 0]) });
      const b = rustNow<any>("lathe_state", { job: job(a.n, n, mat(a.s), [a.drill.d, a.drill.z]) });
      assert.equal(bits(mat(b.s)), want.s, `n=${n} halves`);
      assert.deepEqual(b.drill, want.drill);
      if (n > 0) assert.deepEqual(b.tip ?? a.tip, want.tip);
    }
  }
  assert.equal(k, pinned.length); assert.ok(k >= 21);
});
