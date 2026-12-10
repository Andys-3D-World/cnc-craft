import "./rustGen.ts"; // loads the WebAssembly (G-code is read for the simulation only in Rust)
import test from "node:test";
import assert from "node:assert/strict";
import { chuckMeshes, movesFromProgram, tailMesh, toolMeshes, type Tri, type TurnMove } from "../src/lathe/latheSim.ts";
import { latheEdge, latheOutline, latheRefDz, latheReplay, type LatheGrid } from "./camParts.ts"; // the simulation runs only in Rust (lathesim.rs)
import type { LatheJob, LatheOp, Pt } from "../src/lathe/turn.ts";
import { DEFAULT_LATHE_TOOLS as T, latheGcode, planLathe, simText } from "./latheHelp.ts";
import { parseGcodeProgram } from "../src/sim/gcodeParser.ts";
import { lathePresets } from "../src/lathe/lathePresets.ts";
import * as GP from "../src/sim/gcodeParser.ts";

const LATHE_PRESETS = lathePresets(); // Rust table (src-wasm/lathepresets.rs)
const near = (a: number, b: number, t = 1e-6, m = "") => assert.ok(Math.abs(a - b) <= t, `${m} ${a} ≠ ${b}`);
const OPS: LatheOp[] = [{ kind: "face", on: true, tool: "l1" }, { kind: "rough", on: true, tool: "l1" }, { kind: "finish", on: true, tool: "l2" }, { kind: "drill", on: true, tool: "l4", depth: 12 }, { kind: "groove", on: true, tool: "l3", z: -28, width: 4, d: 14 }];
const JOB: LatheJob = { stockD: 30, faceAllow: 1, stickOut: 60, margin: 3, allowX: 0.2, allowZ: 0.05, vc: 90, maxRpm: 1500, safeX: 3, safeZ: 5, clear: 0.5, tailOn: false, tailD: 8, tailZ: 0, ops: OPS };
const PROF: Pt[][] = [[{ z: 0, r: 0 }, { z: 0, r: 6 }, { z: -15, r: 6 }, { z: -15, r: 10 }, { z: -30, r: 10 }, { z: -40, r: 13 }]];
const plan = planLathe({ job: JOB, tools: T, profile: PROF });
const build = (xMode: "radius" | "g7", xSign: 1 | -1) => parseGcodeProgram(latheGcode(plan, JOB, { xMode, xSign, spindle: "auto", dir: "M3" }, simText).split("\n"));
const STOCK = { R: 15, front: 1, stickOut: 60 };
const at = (r: { g: LatheGrid }, a: Float64Array, z: number) => a[Math.round((z - r.g.z0) / r.g.h)];
/** Stand am Ende des Programms */
const replayEnd = (mv: TurnMove[], mesh = false, seg = 72) => { const r = latheReplay(mv, STOCK, [[mv.length, 0]], mesh, seg); return { ...r, ...r.states[0] }; };

test("the program replayed from its text gives the planned part, in every X mode, with the right tools and no warnings", () => {
  assert.deepEqual(plan.issues.filter(i => i.hard), []);
  for (const [mode, sign, k] of [["radius", 1, 1], ["radius", -1, -1], ["g7", 1, 2], ["g7", -1, -2]] as const) {
    const p = build(mode, sign), mv = movesFromProgram(p, k, T, GP.MOVE_RAPID), r = replayEnd(mv);
    assert.deepEqual(r.warnings, [], `${mode} ${sign}`);
    assert.deepEqual([...new Set(mv.filter(m => !m.rapid).map(m => m.tool!.id))], ["l1", "l2", "l4", "l3"]);
    for (const [z, v] of [[-7, 6], [-20, 10], [-26, 7], [-35, 11.5]]) near(at(r, r.S, z), v, 0.06, `${mode}${sign} z ${z}`);
    near(at(r, r.bore, -5), 2.5, 0.01); near(at(r, r.bore, -14), 0, 1e-9);
  }
});

test("jumping back and forth gives exactly the same material as playing straight through", () => {
  const p = build("radius", 1), mv = movesFromProgram(p, 1, T, GP.MOVE_RAPID), n = mv.length;
  const pos = [0, 5, 50, 119, 120, 121, 240, n - 1, n], order = [8, 0, 5, 2, 7, 1, 6, 3, 4], steps: [number, number][] = [];
  for (let i = 0; i <= n; i += 7) steps.push([i, 0]);
  // der Reihe nach in einer Simulation: geradeaus, durcheinander, zurück an den Anfang, dann in Schritten vorwärts
  const r = latheReplay(mv, STOCK, [...pos.map(i => [i, 0.4] as [number, number]), ...order.map(k => [pos[k], 0.4] as [number, number]), [0, 0], ...steps]);
  const st = r.states, straight = st.slice(0, pos.length), jumped = st.slice(pos.length, pos.length + order.length);
  order.forEach((k, j) => { assert.deepEqual(jumped[j].S, straight[k].S, `Stelle ${pos[k]}`); assert.deepEqual(jumped[j].bore, straight[k].bore, `Stelle ${pos[k]}`); });
  // am Anfang ist noch alles da, es wird nie wieder mehr
  near(at(r, st[pos.length + order.length].S, -20), 15);
  let last = Infinity;
  for (const s of st.slice(pos.length + order.length + 1)) { let v = 0; for (const x of s.S) if (x > 0) v += x * x; assert.ok(v <= last + 1e-6); last = v; }
  assert.equal(st.length, pos.length + order.length + 1 + steps.length);
});

test("a foreign program with a rapid through the part is reported with its line", () => {
  const lines = ["G21", "G90", "M3 S500", "G0 Z5 (T1)", "G0 X20", "G0 Z-10", "G0 X5", "G1 Z-20 F50", "M30"], p = parseGcodeProgram(lines);
  const r = latheReplay(movesFromProgram(p, 1, T, GP.MOVE_RAPID), STOCK, []);
  assert.deepEqual([...new Set(r.warnings)], [6]);
});

const valid = (t: Tri, name: string) => { assert.ok(t.index.length % 3 === 0, name); const n = t.data.length / 8; for (const i of t.index) assert.ok(i < n, name); for (const v of t.data) assert.ok(Number.isFinite(v), name); };
/** chuck, tail and tool come from Rust (src-ui/lathemesh.rs via the core): never empty */
const full = (t: Tri, name: string) => { assert.ok(t.index.length > 0 && t.data.length > 0, name + " empty"); valid(t, name); };
/** Rauminhalt eines geschlossenen Netzes */
const volume = (ts: Tri[]) => { let v = 0; for (const t of ts) for (let i = 0; i < t.index.length; i += 3) { const q = [0, 1, 2].map(k => t.index[i + k] * 8), P = (k: number, a: number) => t.data[q[k] + a]; v += (P(0, 0) * (P(1, 1) * P(2, 2) - P(1, 2) * P(2, 1)) - P(0, 1) * (P(1, 0) * P(2, 2) - P(1, 2) * P(2, 0)) + P(0, 2) * (P(1, 0) * P(2, 1) - P(1, 1) * P(2, 0))) / 6; } return Math.abs(v); };

test("meshes: valid, closed, the volume matches the profile, the cut view leaves a quarter out", () => {
  const mv = movesFromProgram(build("radius", 1), 1, T, GP.MOVE_RAPID), r = replayEnd(mv, true, 180);
  const [m, c] = r.mesh!;
  for (const [k, t] of Object.entries(m)) valid(t, k);
  let want = 0;
  for (let i = 0; i < r.g.n; i++) if (r.S[i] > 0) want += Math.PI * (r.S[i] ** 2 - Math.min(r.S[i], r.bore[i]) ** 2) * r.g.h;
  near(volume([m.raw, m.done]) / want, 1, 0.02);
  for (const [k, t] of Object.entries(c)) valid(t, "cut " + k);
  assert.ok(c.face.index.length > 0 && m.face.index.length === 0);
  // vorne oben (y < 0, z > 0) ist offen
  for (const t of [c.raw, c.done]) for (let i = 0; i < t.data.length; i += 8) assert.ok(!(t.data[i + 1] < -0.5 && t.data[i + 2] > 0.5));
  const ch = chuckMeshes(-60, 15); full(ch.body, "chuck"); full(ch.jaws, "jaws"); full(tailMesh(0, 12), "tail");
  for (let i = 0; i < ch.jaws.data.length; i += 8) assert.ok(ch.jaws.data[i] <= -60 + 1e-4 && Math.hypot(ch.jaws.data[i + 1], ch.jaws.data[i + 2]) >= 15 - 0.01);
});

test("the drawn cutting edge is the edge that is calculated with", () => {
  for (const p of [...LATHE_PRESETS.map((q, i) => ({ ...q.tool, id: "p" + i, num: i, name: q.name })), ...T]) {
    for (const side of [-1, 1] as const) { const q = toolMeshes(p, side); full(q.insert, p.name); full(q.holder, p.name); }
    if (p.type !== "turn") continue;
    const dz = latheRefDz(p), o = latheOutline(p), E = latheEdge(p, o.map(([z]) => z + dz));
    let low = Infinity;
    o.forEach(([z, r], k) => { low = Math.min(low, r); const e = E[k]; if (e < 1e6) assert.ok(r >= e - 0.02, `${p.name}: ${z} ${r} < ${e}`); });
    near(low, 0, 0.03, p.name);
  }
});
