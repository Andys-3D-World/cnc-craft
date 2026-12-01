// Circuit board → shapes: the answers of the former TypeScript (src/pcb/pcbJob.ts, gerberBox, bySize) are pinned in
// tests/fixtures/pcbjob-cases.json.gz; `cargo test same_pcbjob` runs the same calls in Rust (pcbjob.rs), and this test asks
// Rust (WebAssembly) for every call too.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/pcbJobRust.test.ts
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { rustNow } from "../src/wasm/rustNow.ts";
import * as J from "../src/pcb/pcbJob.ts";
import * as G from "../src/pcb/gerber.ts";
import * as E from "../src/pcb/excellon.ts";

const file = new URL("./fixtures/pcbjob-cases.json.gz", import.meta.url);
const json = (v: unknown) => JSON.parse(JSON.stringify(v === undefined ? null : v));

/** seeded random numbers (the same cases on every run) */
function rnd(seed: number) {
  let s = seed >>> 0;
  return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; };
}

function cases(): [unknown[], unknown][] {
  const out: [unknown[], unknown][] = [];
  const j = J as any, g = G as any, e = E as any;
  const add = (call: unknown[], f: () => unknown) => out.push([json(call), json(f())]);

  // ---- roles ----
  const names = ["a.gbr", "x-F_Cu.gbr", "x-B_Cu.gbr", "x-F_Mask.gbr", "x-Edge_Cuts.gbr", "b.GTL", "b.gbl", "b.gko", "b.gto", "copper_top.gbr", "profile.gbr",
    "dir/sub\\x-F.Cu.gbr", "C:\\pcb\\board-b-cu.gbr", "top_layer.gbr", "toplayer.gbr", "top-copper.gbr", "bottom_layer.gbr", "botlayer.gbr", "bot.copper.gbr", "copperbot.gbr",
    "fab.gbr", "fabric.gbr", "fab_top.gbr", "x.fab", "my-fab", "paste.gbr", "silkscreen.gbr", "legend.gbr", "courtyard.gbr", "board.gts", "board.gbs", "board.gtp", "board.gbp",
    "board.stc", "board.sts", "board.plc", "board.pls", "board.crc", "board.crs", "board.cmp", "board.sol", "board.top", "board.bot", "board.gm1", "board.gml", "board.gm3",
    "board.oln", "board.dim", "edgecuts.gbr", "edge.cuts", "edge-cuts.gbr", "outline.gbr", "board_shape.gbr", "boardshape.gbr", "board-shape.gbr", "b.GKO", "B.GBL", "f-cu",
    "fcu.gbr", "f_cu", "b__cu", "readme.txt", "", "drill.drl", "top.gtl.bak", "x.gtl ", "Ünïcode-F_Cu.gbr", "mask-F_Cu.gbr", "silk_top.gtl", "profile-top.gtl", "fab\u00e9.gbr", "fab_.gbr", "fab1.gbr"];
  const funcs = ["", "Copper,L1,Top", "Copper,L2,Bot", "Copper,L4,Bot,Signal", "copper,l1,top", "Copper,L2,Inr", "Profile,NP", "Profile", "Plated,1,2,PTH", "NonPlated,1,2,NPTH",
    "Soldermask,Top", "Legend,Top", "Copper,,Top", "Copper,Top", "Copper,L1,Top\nX", "Copper,L1\n,Top", "Copper,\u2028,Top", "COPPER,L3,BOTTOM", "profileX", " Profile", "Copper,L1,Toplayer"];
  for (const n of names) for (const f of ["", ...funcs.slice(1, 8)]) add(["role", n, f], () => j.guessRole(n, f));
  for (const f of funcs) add(["role", "x.gbr", f], () => j.guessRole("x.gbr", f));

  // ---- real files (read in Rust) ----
  const parsed = (JSON.parse(readFileSync(new URL("./fixtures/pcbparse-cases.json", import.meta.url), "utf8")) as { name: string; kind: string; text: string }[])
    .flatMap(c => { try { return [{ name: c.name, kind: c.kind, r: c.kind === "gerber" ? g.parseGerber(c.text) : e.parseExcellon(c.text) }]; } catch { return []; } });
  const gerbers = parsed.filter(p => p.kind === "gerber").map(p => p.r), drills = parsed.filter(p => p.kind !== "gerber").map(p => p.r);
  for (const gb of gerbers) add(["gerberBox", gb.objs], () => g.gerberBox(gb.objs));
  add(["gerberBox", []], () => g.gerberBox([]));
  for (const d of drills) add(["bySize", d.holes], () => e.bySize(d.holes));
  add(["bySize", [{ x: 0, y: 0, d: 0.8 }, { x: 1, y: 0, d: 0.804 }, { x: 2, y: 0, d: 0.805 }, { x: 3, y: 0, d: 0.795 }, { x: 4, y: 0, d: 3.2 }, { x: 5, y: 0, d: 0.1 }, { x: 6, y: 0, d: 1.005 }]],
    () => e.bySize([{ x: 0, y: 0, d: 0.8 }, { x: 1, y: 0, d: 0.804 }, { x: 2, y: 0, d: 0.805 }, { x: 3, y: 0, d: 0.795 }, { x: 4, y: 0, d: 3.2 }, { x: 5, y: 0, d: 0.1 }, { x: 6, y: 0, d: 1.005 }]));

  // ---- outlines from loose lines ----
  const r = rnd(7);
  const soups: [number, number][][][] = gerbers.map(gb => gb.lines);
  for (let k = 0; k < 40; k++) {
    const lines: [number, number][][] = [];
    const loops = 1 + Math.floor(r() * 3);
    for (let q = 0; q < loops; q++) {
      const cx = r() * 100, cy = r() * 100, rad = 1 + r() * 30, n = 3 + Math.floor(r() * 9);
      const ring: [number, number][] = Array.from({ length: n }, (_, i) => [cx + rad * Math.cos(2 * Math.PI * i / n), cy + rad * Math.sin(2 * Math.PI * i / n)]);
      // cut the ring into pieces, some reversed, ends a little apart
      let i = 0;
      while (i < n) {
        const len = 1 + Math.floor(r() * 3), piece = Array.from({ length: Math.min(len, n - i) + 1 }, (_, t) => ring[(i + t) % n].slice() as [number, number]);
        if (r() < 0.3) { const p = piece[0]; p[0] += (r() - 0.5) * 0.08; }
        lines.push(r() < 0.5 ? piece.reverse() : piece);
        i += len;
      }
    }
    if (r() < 0.3) lines.push([[r() * 50, r() * 50], [r() * 50, r() * 50]]);
    if (r() < 0.2) lines.push(...lines.slice(0, 4).map(l => l.slice()));
    if (r() < 0.2) lines.push([[1, 1], [1, 1]], [[2, 2]]);
    for (let t = lines.length - 1; t > 0; t--) { const s = Math.floor(r() * (t + 1)); [lines[t], lines[s]] = [lines[s], lines[t]]; }
    soups.push(lines);
  }
  const sq = [[[0, 0], [40, 0]], [[40, 30], [40, 0]], [[0, 30], [40, 30]], [[0, 30], [0, 0.02]]] as [number, number][][];
  soups.push([...sq, [[10, 10], [15, 10], [15, 15], [10, 15], [10, 10]], ...sq.map(l => l.slice()), [[50, 0], [60, 0]]], [], [[[0, 0], [0, 0.04], [0.01, 0]]],
    [[[0, 0], [0.1, 0], [0.1, 0.1], [0, 0.1], [0, 0]]], [[[0, 0], [10, 0]], [[10, 0], [10, 10]], [[10, 10], [0, 0.049]]], [[[0, 0], [10, 0]], [[10, 0], [10, 10]], [[10, 10], [0, 0.051]]]);
  for (const s of soups) for (const tol of [0.05, 0.1]) add(["loops", s, tol], () => j.outlineLoops(s, tol));

  // ---- boards, placing and shapes ----
  const files = (sets: { role: string; gerber?: any; drill?: any }[]) => sets.map(f => ({ role: f.role, gerber: f.gerber ? { lines: f.gerber.lines, objs: f.gerber.objs } : undefined, drill: f.drill ? { holes: f.drill.holes, slots: f.drill.slots } : undefined }));
  const boards: any[] = [];
  const sets: any[][] = [];
  for (let k = 0; k < gerbers.length; k++) {
    const d = drills[k % Math.max(1, drills.length)];
    sets.push(files([{ role: "outline", gerber: gerbers[k] }, { role: "top", gerber: gerbers[(k + 1) % gerbers.length] }, ...(d ? [{ role: "drill", drill: d }] : [])]));
    sets.push(files([{ role: "bottom", gerber: gerbers[k] }, ...(d ? [{ role: "drill", drill: d }] : [])]));
    sets.push(files([{ role: "ignore", gerber: gerbers[k] }]));
  }
  sets.push(files(drills.map(d => ({ role: "drill", drill: d }))), [], files([{ role: "outline", gerber: { lines: soups[soups.length - 6], objs: [] } }, { role: "drill", drill: { holes: [{ x: 1, y: 1, d: 1 }, { x: 100, y: 100, d: 3 }], slots: [{ pts: [[0, 0], [5, 0]], d: 2 }] } }]));
  for (const s of sets) add(["board", s], () => { const b = j.boardOf(s); if (b) boards.push(b); return b; });
  for (const b of boards) add(["holesOff", b], () => j.holesOff(b));

  const tools = [{ id: "d8", type: "drill", diameter: 0.8 }, { id: "d1", type: "drill", diameter: 1.0 }, { id: "d1b", type: "drill", diameter: 1.04 }, { id: "e1", type: "endmill", diameter: 1 },
    { id: "e2", type: "endmill", diameter: 2 }, { id: "e08", type: "endmill", diameter: 0.8 }, { id: "v", type: "vbit", diameter: 3.2 }, { id: "c", type: "chamfer", diameter: 1 },
    { id: "b1", type: "ball", diameter: 1.5 }, { id: "n1", type: "bullnose", diameter: 0.6 }, { id: "x", type: "other", diameter: 0.5 }];
  const ds = [0.3, 0.55, 0.6, 0.75, 0.8, 0.83, 0.851, 0.85, 0.9, 1, 1.02, 1.05, 1.051, 1.6, 2, 2.04, 2.06, 3.2, 6];
  for (const d of ds) {
    for (const t of [...tools, null]) add(["holeMode", d, t], () => j.holeMode(d, t));
    for (const ts of [tools, tools.slice().reverse(), tools.filter(t => t.type !== "drill"), [], [tools[1], tools[2]], [tools[2], tools[1]]]) add(["pickHoleTool", d, ts], () => j.pickHoleTool(d, ts));
  }
  for (const [pts, d] of [[[[0, 0], [5, 0]], 2], [[[1, 2], [1, 2.0000001]], 1], [[[0, 0], [3, 4]], 0.8], [[[0, 0]], 1], [[[0, 0], [1, 1], [2, 2]], 1], [[[-5, 3], [7, -9]], 3.175]] as [[number, number][], number][])
    add(["slotOutline", pts, d], () => j.slotOutline(pts, d));

  const iso = (b: any) => [{ pts: [{ x: b.box.x0 + 1, y: b.box.y0 + 1 }, { x: b.box.x0 + 3, y: b.box.y0 + 1 }, { x: b.box.x0 + 3, y: b.box.y0 + 2 }], closed: true, pass: 0 },
    { pts: [{ x: b.box.x0, y: b.box.y1 }, { x: b.box.x1, y: b.box.y0 }], closed: false, pass: 1 }];
  for (const b of boards) for (const mirror of [false, true]) for (const at of [{ x: 10, y: 5 }, { x: -3.5, y: 0.25 }]) for (const pick of [tools, tools.slice(3), []]) {
    const holeDs = [...new Set([...b.holes, ...b.slots].map((h: any) => h.d))];
    const drillTools = holeDs.map(d => [d, j.pickHoleTool(d, pick)]);
    const o = { at, mirror, iso: { lines: iso(b), toolId: "v", depth: 0.1 }, drill: { tools: drillTools, depth: 1.9 }, outline: { tool: { id: "e2", diameter: 2 }, depth: -1.8, tabs: true } };
    for (const v of [o, { ...o, iso: null, outline: null }, { ...o, drill: null, outline: { ...o.outline, tabs: false } }])
      add(["build", b, v], () => {
        const m = new Map(v.drill ? (v.drill.tools as [number, unknown][]) : []);
        return j.buildDescs(b, { place: j.placer(b.box, v.at, v.mirror), mirror: v.mirror, iso: v.iso,
          drill: v.drill ? { tool: (d: number) => m.get(d) ?? null, depth: v.drill.depth } : null, outline: v.outline });
      });
  }
  return out;
}

test("pcb job: pinned answers, and Rust gives the same", () => {
  const live = typeof (J as any).outlineLoops === "function"; // the window's own code (gone since 1.12.2026)
  if (live) {
    const out = JSON.stringify(cases()) + "\n";
    if (process.env.UPDATE_FIXTURES || !existsSync(file)) writeFileSync(file, gzipSync(out, { level: 9 }));
    assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – UPDATE_FIXTURES=1 after a wanted change");
  }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][];
  assert.ok(pinned.length > 1000, "cases: " + pinned.length);
  const r = rustNow<unknown[]>("pcb_job_check", { calls: pinned.map(c => c[0]) });
  if (r === null && live) return; // Rust's twin not built yet
  assert.ok(Array.isArray(r) && r.length === pinned.length, "no answer from Rust");
  const bad = pinned.flatMap(([c, want], i) => JSON.stringify(r![i]) === JSON.stringify(want) ? [] : [`${JSON.stringify(c).slice(0, 160)} → ${JSON.stringify(r![i]).slice(0, 200)} want ${JSON.stringify(want).slice(0, 200)}`]);
  assert.deepEqual(bad.slice(0, 8), [], `${bad.length} differ`);
});
