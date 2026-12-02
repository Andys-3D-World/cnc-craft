// Lathe window, 2D preview: the material after the first n moves comes from Rust (lathe.rs material_state, WebAssembly
// "lathe_state"), also when it goes on from an earlier state – exactly as the former window code (sweep in turn.ts).
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { DEFAULT_LATHE_TOOLS as T, refDz, shapeOf, sweep, type LatheJob, type LatheOp, type LatheTool, type Pt } from "../src/lathe/turn.ts";
import { planLathe } from "./latheHelp.ts";
const trig = (deg: number) => { const a = deg * Math.PI / 180; return [Math.sin(a), Math.cos(a), Math.tan(a)]; };
const ops = (o: any): LatheOp[] => ([["face", "l1"], ["rough", "l1"], ["finish", "l2"], ["drill", "l4"], ["groove", "l3"], ["part", "l3"]] as any[]).map(([kind, tool]) => ({ kind, tool, on: kind in o, ...(o[kind] || {}) }));
const JOB = (o: any, x: Partial<LatheJob> = {}): LatheJob => ({ stockD: 30, faceAllow: 1, stickOut: 60, margin: 3, allowX: 0.2, allowZ: 0.05, vc: 90, maxRpm: 1500, safeX: 3, safeZ: 5, clear: 0.5, tailOn: false, tailD: 8, tailZ: 0, ops: ops(o), ...x } as any);
const SHAFT: Pt[][] = [[{ z: 0, r: 0 }, { z: 0, r: 6 }, { z: -15, r: 6 }, { z: -15, r: 10 }, { z: -30, r: 10 }, { z: -40, r: 13 }]];
const tool = (t: LatheTool) => { const s = shapeOf(t); return { id: t.id, num: t.num, name: t.name, type: t.type, hand: t.hand, nose: t.nose, width: t.width, dia: t.dia, ap: t.ap, feed: t.feed, vcPct: t.vcPct, aL: s.aL, aR: s.aR, trigL: trig(s.aL), trigR: trig(s.aR) }; };
test("lathe dialog material: window = Rust", () => {
  let checked = 0;
  for (const [j, prof] of [[JOB({ face: {}, rough: {}, finish: {} }), SHAFT], [JOB({ face: {}, rough: {}, finish: {}, drill: { depth: 12 }, groove: { z: -28, width: 5, d: 14 }, part: {} }), SHAFT], [JOB({ face: {}, rough: { tool: "l2" }, finish: {} }, { stockD: 40 }), SHAFT]] as [LatheJob, Pt[][]][]) {
    const plan = planLathe({ job: j, tools: T, profile: prof });
    const total = plan.runs.reduce((n, r) => n + r.moves.length, 0);
    for (const n of [0, 1, 5, Math.floor(total / 3), Math.floor(total / 2), total - 1, total]) {
      // window (old stateAt, from scratch)
      const S = plan.stock.slice(); let drill = { d: 0, z: 0 }, k = 0, tip: any = null, cn = 0;
      outer: for (const run of plan.runs) { const sh = shapeOf(run.tool), dz = refDz(run.tool); let pz = j.faceAllow + j.safeZ, pr = j.stockD / 2 + j.safeX;
        for (const m of run.moves) { if (k >= n) break outer; if (!m.rapid) { if (run.tool.type === "drill") drill = { d: run.tool.dia, z: Math.min(drill.z, m.z) }; else sweep(S, plan.grid, sh, pz - dz, pr, m.z - dz, m.r); } tip = { z: m.z, r: m.r, run: plan.runs.indexOf(run) }; cn = k + 1; pz = m.z; pr = m.r; k++; } }
      // Rust, in two halves (like the cache in the window)
      const half = Math.floor(n / 2);
      const job0 = (from: number, to: number, s: Float64Array, d: number[]) => ({ z0: plan.grid.z0, h: plan.grid.h, n: plan.grid.n, s: Array.from(s, v => Number.isFinite(v) ? v : null), drill: d, from, to, startZ: j.faceAllow + j.safeZ, startR: j.stockD / 2 + j.safeX, runs: plan.runs.map(r => ({ tool: tool(r.tool), moves: r.moves.map(m => ({ rapid: m.rapid, z: m.z, r: m.r })) })) });
      const a = rustNow<any>("lathe_state", { job: job0(0, half, plan.stock, [0, 0]) });
      const b = rustNow<any>("lathe_state", { job: job0(a.n, n, Float64Array.from(a.s, (v: any) => v ?? NaN), [a.drill.d, a.drill.z]) });
      const got = Float64Array.from(b.s, (v: any) => v ?? NaN);
      assert.equal(got.length, S.length);
      for (let i = 0; i < S.length; i++) if (!(got[i] === S[i] || (Number.isNaN(got[i]) && Number.isNaN(S[i])))) assert.fail(`n=${n} i=${i}: ${got[i]} vs ${S[i]}`);
      assert.deepEqual(b.drill, drill); assert.equal(b.n === n || n === 0 ? true : b.n, true);
      if (n > 0) assert.deepEqual(b.tip ?? a.tip, tip);
      checked++;
    }
  }
  assert.ok(checked >= 21);
});
