// Small rules: TypeScript (src/stopPlan.ts, jobOrigin.ts anchorPoint/extentFromHead, sim/simStops.ts,
// editor/selectSimilar.ts, syncStamp.ts) and Rust (src-tauri/src/rules.rs) must decide the same. Spindle direction, the
// "start job here" command, laser preset values, inlay parts and the WCS rules are only in Rust now (pinned answers). Calls are [name, ...args]; the answers are pinned
// in tests/fixtures/rules-cases.json.gz; `cargo test same_rules` runs the same calls in Rust. The simulation stops get the
// moves of a program as the window has them (line, start, duration, kind).
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/rulesRust.test.ts
import "./rustGen.ts"; // loads the WebAssembly (G-code is read for the simulation only in Rust)
import { test } from "node:test";
import { rustNow } from "../src/wasm/rustNow.ts";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { registerHooks } from "node:module";
import ts from "typescript";
import { existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Pfade ohne Endung und JSON ohne Attribut wie unter Vite (wie in nodeGraph.test.ts) – für die src-Module ohne Endungen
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

const sp = await import("../src/stopPlan.ts");
const sd = await import("../src/spindleDir.ts");
const jo = await import("./camParts.ts"); // anchorPoint, extentFromHead: only in Rust (rules.rs)
const ss = await import("../src/sim/simStops.ts");
const sel = await import("../src/editor/selectSimilar.ts");
const { parseGcodeProgram } = await import("../src/sim/gcodeParser.ts");
G.window ??= { dispatchEvent() {}, addEventListener() {} };
G.CustomEvent ??= class { type: string; constructor(type: string) { this.type = type; } };
const lp = await import("../src/laserPresets.ts");
const st = await import("../src/shapeTransform.ts");
const wcs = await import("../src/wcs.ts");
const sync = { ...await import("../src/syncStamp.ts"), syncFields: jo.syncFields };

const file = new URL("./fixtures/rules-cases.json.gz", import.meta.url);
const json = (v: unknown) => JSON.parse(JSON.stringify(v === undefined ? null : v));
// rules whose TypeScript twin is gone (only Rust): the pinned answer stays, and Rust (WebAssembly) must give it here too
const pinned = new Map<string, unknown>((JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][]).map(([c, r]) => [JSON.stringify(c), r]));
const rust1 = (call: unknown[]) => (rustNow<unknown[]>("rules_check", { calls: [call] }) ?? [])[0];
function fromPin(call: unknown[]): unknown {
  const k = JSON.stringify(json(call));
  assert.ok(pinned.has(k), "no pinned answer: " + k.slice(0, 80));
  assert.deepEqual(rust1(json(call)), pinned.get(k), k.slice(0, 80));
  return pinned.get(k);
}

test("small rules: pinned result for Rust (rules-cases.json.gz)", () => {
  const cases: [unknown[], unknown][] = [];
  const add = (call: unknown[], r: unknown) => cases.push([json(call), json(r)]);

  // ---- Stopp ohne Job ----
  for (const s of ["Run", "Run:1", "Hold", "Hold:0", "Hold:1", "Jog", "Home", "Idle", "Alarm", "Alarm:1", "Door:0", "Check", "Sleep", "", "run", ":Run"]) {
    add(["stopPlanFor", s], sp.stopPlanFor(s));
    for (const w of [0, 2999, 3000]) add(["holdSettled", s, w], sp.holdSettled(s, w));
  }
  add(["holdSettled", "Hold:1", 500, 400], sp.holdSettled("Hold:1", 500, 400));

  // ---- Spindel M3/M4 ----
  for (const inv of [false, true]) for (const want of ["M3", "M4"] as const) {
    store.set("cnc_craft_spindle_invert", inv ? "1" : "0");
    assert.equal(sd.spindleCode(want), fromPin(["spindleCode", want, inv]));   // the window asks Rust only
    add(["spindleCode", want, inv], fromPin(["spindleCode", want, inv]));
  }
  store.delete("cnc_craft_spindle_invert");

  // ---- Auftrag hier starten ----
  const boxes = [{ x0: 0, y0: 0, x1: 120, y1: 80 }, { x0: -10.5, y0: 3.25, x1: 40.0004, y1: 77.7777 }, { x0: 5, y0: 5, x1: 5, y1: 5 }, { x0: 1e21, y0: -0.0004, x1: 1e21, y1: 0.0006 }];
  for (const b of boxes) for (const a of [...jo.JOB_ANCHORS, "xx", "t", ""] as any[]) {
    add(["anchorPoint", b, a], jo.anchorPoint(b, a));
    add(["jobHereCommand", b, a], fromPin(["jobHereCommand", b, a]));
    add(["extentFromHead", b, a], jo.extentFromHead(b, a));
  }

  // ---- Simulation: M0/M1 und Anhalten ----
  const HALT = ["G21 G90", "M0", "M1", "m0", "M 0", "M00", "M001", "M10", "M01.5", "M0.", "(M0) G1 X1", "G1 X1 ; M0", "G1 X1 (M1", "M30", "M100", "M2", "N10 M1 (pause)",
    "G1 X5M0", "M\t1", "MM0", "M0M1", "%", "", "M02", "M011", "G4 P1 M01", "M0;", "M1(x)"];
  add(["haltLines", HALT], fromPin(["haltLines", HALT]));
  const PROGS = [
    ["G21 G90", "G0 Z5", "G0 X0 Y0", "G1 Z-1 F300", "G1 X50 F800", "M0", "G1 Y30", "G1 X0", "M1", "G2 X10 Y40 I10 J0", "G1 Y0", "G0 Z5", "M30"],
    ["G0 X0 Y0", "G1 X10 F600", "G1 X10", "G1 X20", "(comment)", "", "G1 Y10", "G0 X0 Y0"],
    ["G0 X1"],
    ["(only a comment)"],
  ];
  for (const lines of PROGS) {
    const p = parseGcodeProgram(lines, {});
    const prog = { n: p.n, line: Array.from(p.line), t0: Array.from(p.t0), dur: Array.from(p.dur), type: Array.from(p.type), totalTime: p.totalTime, linesLen: p.lines.length };
    const T = p.totalTime;
    const times = [0, 1e-6, 1e-5, T * 0.1, T * 0.33, T * 0.5, T * 0.75, T - 1e-6, T, T + 1];
    for (const rules of [{ single: true, breaks: [], halts: [] }, { single: false, breaks: [3, 6, 6, -1, 999], halts: [] }, { single: false, breaks: [], halts: rust1(["haltLines", lines]) as number[] },
      { single: true, breaks: [2, 7], halts: rust1(["haltLines", lines]) as number[] }, { single: false, breaks: [], halts: [] }])
      for (const from of times) for (const to of [T, from + T * 0.2]) add(["nextStop", prog, from, to, rules], ss.nextStop(p, from, to, { ...rules, breaks: new Set(rules.breaks) }));
    for (const now of times) for (const dir of [1, -1] as const) add(["stepLine", prog, now, dir], ss.stepLine(p, now, dir));
    for (const f of [1, 0.5, 2, 0.001, 0, -1]) add(["scaledTime", prog, f], ss.scaledTime(p, f));
  }

  // ---- Ähnliches auswählen ----
  for (const s of [{ type: "line" }, { type: "arc" }, { type: "polyline", closed: false }, { type: "polyline", closed: true }, { type: "polyline" }, { type: "polyline", closed: 0 },
    { type: "polyline", closed: "x" }, { type: "circle" }, { type: "rect" }, { type: "text" }, {}]) add(["isOpenShape", s], sel.isOpenShape(s));
  const sizes = [{ key: "a", w: 10, h: 20 }, { key: "b", w: 20, h: 10 }, { key: "c", w: 10.1, h: 20 }, { key: "d", w: 10.11, h: 20 }, { key: "e", w: 5, h: 5 }, { key: "f", w: 5.05, h: 4.95 },
    { key: "a", w: 99, h: 1 }, { key: "g", w: 0, h: 0 }, { key: "h", w: 20, h: 10.1 }];
  for (const a of sizes) for (const b of sizes) add(["sameSize", a, b, sel.SIZE_TOL_MM], fromPin(["sameSize", a, b, sel.SIZE_TOL_MM]));
  for (const refs of [["a"], ["e"], ["a", "e"], ["g"], [], ["zz"], ["d", "h"]]) for (const tol of [0.1, 0, 1])
    add(["unitsOfSameSize", sizes, refs, tol], fromPin(["unitsOfSameSize", sizes, refs, tol]));

  // ---- Plasma: Zündungen ----
  const PL = ["G21 G90", "M3 S100", "G1 X10", "M5", "M3", "M3 S0", "M03 S50", "M4 S0.5", "M3 S-5", "M3 S.5", "M3 S5.", "(M3 S100)", "G0 X1 ; M3 S100", "M30", "M34", "M3.5 S10",
    "m3 s20", "M 3 S 7", "M3 S0.0", "M3 S00", "M003 S1", "M3S0", "G1 X5 M3 S10 F100", "M3 (S0", "M4 SS5", "M3 S12.5.5", "M5 M3 S0 S5", "M03"];
  for (const [from, to] of [[0, PL.length], [5, 12], [-3, 4], [10, 999], [8, 8], [12, 3]]) add(["countPierces", PL, from, to], fromPin(["countPierces", PL, from, to]));
  add(["countPierces", PL], fromPin(["countPierces", PL]));
  // Grenzfälle aus einer Fehlerprüfung: erst ein S ohne Zahl, dann S0; Start vor der ersten Zeile mit einer Zündung
  const PL2 = ["M3 SX S0", "M3 S10", "M4 S.0", "M3 S 0 S5"];
  for (const [from, to] of [[-2, 2], [0, 4], [-1, 1]]) add(["countPierces", PL2, from, to], fromPin(["countPierces", PL2, from, to]));
  add(["countPierces", []], fromPin(["countPierces", []]));

  // ---- Laser-Vorlagen: jede Vorlage, jede Laserart, viele Leistungen ----
  for (const p of lp.laserPresets()) for (const kind of lp.LASER_KINDS) for (const watt of [0, 0.3, 2, 5, 10, 20, 40, 50, 80, 130, 30, 100, 1e6])
    add(["presetValues", p, kind, watt], fromPin(["presetValues", p, kind, watt]));
  for (const p of [{ id: "x", mat: "m", thick: 0, op: "cut", diode: [100, 50, 1] }, { id: "y", mat: "m", thick: 0, op: "engrave", co2: [5, 23000, 1] },
    { id: "z", mat: "m", thick: 0, op: "cut", fiber: [100, 2000, 7] }] as any[]) for (const kind of lp.LASER_KINDS) for (const watt of [1, 10, 60])
    add(["presetValues", p, kind, watt], fromPin(["presetValues", p, kind, watt]));

  // ---- Inlay: Tasche + Stecker ----
  const PX = st.MM_TO_PIXEL;
  let n = 0;
  const poly = (l: [number, number][], extra: Record<string, unknown> = {}) => ({ ...st.createPolyline(l.map(([x, y]) => ({ x: x * PX, y: y * PX })), true, "outside"), id: "p" + ++n, ...extra });
  const circ = (x: number, y: number, r: number, extra: Record<string, unknown> = {}) => ({ ...st.createCircle(x * PX, y * PX, r * PX, "inside"), id: "c" + ++n, ...extra });
  const sets = [
    [poly([[0, 0], [30, 0], [30, 20], [0, 20]])],
    [poly([[0, 0], [30, 0], [15, 25]], { groupId: "g1", gen: { id: "R1" }, tabs: [1], parentChainId: "k", vStart: 2, millingMode: "pocket" }), circ(50, 10, 5, { groupId: "g1" })],
    [circ(10, 10, 3)],
    [poly([[5.5, 1.25], [12.75, 3], [9, 14.5], [2, 8]]), poly([[20, 0], [25, 0], [25, 5]], { bulge: 1 }), circ(-4, 2, 1.5)],
    []
  ];
  for (const sel of sets) for (const v of [{ depth: 3, gap: 0.5 }, { depth: 0.5, gap: 2 }, { depth: 6.25, gap: 0 }]) {
    const ids = sel.map((_, i) => "I" + cases.length + "_" + i);
    add(["inlayParts", sel, v, ids], fromPin(["inlayParts", sel, v, ids]));
  }

  // ---- Koordinatensystem ----
  for (const l of ["[GC:G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0]", "[GC:G1 G55 G17]", "[gc:g0 g59]", "  [GC:G0 G56 G17]  ", "[GC:G0 G54.1 G17]", "[GC:G0 G17]", "[GC:]", "[GC:G57]x",
    "ok", "", "[GC:G0  G58\tG17]", "[GC:G0 G59\nG54]", "[GC:G0 g55]", "[GC:G54 G55]", "[GC:G0 G5 4]", "[GCG54]", "x[GC:G55]"]) add(["parseActiveWcs", l], fromPin(["parseActiveWcs", l]));
  for (const a of ["XY", "Z", "XYZ", "xy", "", "A", "xyzab", "ß"]) add(["zeroCommand", a], wcs.zeroCommand(a));
  for (const l of ["G55", "g56", "G0 G54 X1", "G55 G56", "G54.1 P2", "G054", "G 57", "G0054", "G545", "G59.", "(G55) G0", "G0 ; G57", "G55 (G56", "G5 4", "X1 Y2", "G1G58X5", "G549", "G58G59",
    "M30", "M2", "M02", "M030", "M300", "M20", "M 30", "M2.5", "(M30) G0", "G0 ; M2", "m30", "M3", "M02.", "G1 X5 M30"]) {
    add(["wcsInLine", l], fromPin(["wcsInLine", l]));
    add(["lineResetsWcs", l], fromPin(["lineResetsWcs", l]));
  }

  // ---- Werkstatt-Sync: Stempel ----
  const metas = [null, "", "{}", "null", "[]", "5", "not json", JSON.stringify({ tools: { tombstones: [{ id: "T1", updated: 1700000000000.4, device: "abc-1_X" }, { id: 5 }, null, "x", { id: "a b/ü🙂", updated: "17", device: "d!e#v" }], order: { updated: 12.6, device: "dev1" } },
    laser: [], plasma: "x", lastSync: 99.5 }), JSON.stringify({ laser: { tombstones: "x", order: null }, plasma: { order: { updated: -5, device: 7 } }, lastSync: "abc" }),
    JSON.stringify({ tools: { tombstones: [{ id: "x".repeat(80), updated: 1e400, device: "y".repeat(60) }] } })];
  for (const m of metas) add(["syncMeta", m], fromPin(["syncMeta", m]));
  for (const x of [{ updated: 5.5, device: "pc-1" }, { updated: "12", device: "a b" }, {}, null, { updated: -1, device: ["x"] }, { updated: 1e21 }]) add(["syncFields", x], sync.syncFields(x));
  const lib = [{ id: "a" }, { id: "b" }, { id: "c" }, { id: "a", n: 2 }, { id: "d" }, { id: "e" }];
  for (const order of [["c", "a", "b"], [], ["e", "d", "c", "b", "a"], ["x", "b"], ["b", "a", "b"], ["d"]]) add(["sortByOrder", lib, order], sync.sortByOrder(lib, order));

  assert.ok(cases.length >= 150, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/rulesRust.test.ts after a wanted change");
});

// Haltepunkte der Simulation als Text (halt_lines_now, simulation.ts haltsOf): dieselben Zeilen wie die JSON-Liste
test("halt lines from the program text = halt lines from the list of lines", async () => {
  const { rustNowRaw } = await import("../src/wasm/rustNow.ts");
  const base = ["G21", "G90", "M0", "m01 (pause)", "G1 X1 M1", "(M0 in a comment)", "; M0", "M00", "M001", "M10", "M0.5", "M30", "", "G0 Z5 M0;x", "N10 M1", "M 0", "M6 T2"];
  const big: string[] = [];
  for (let i = 0; i < 20000; i++) big.push(i % 997 === 0 ? "M0" : i % 1009 === 0 ? "M1 (stop)" : `G1 X${i} Y${i % 50}`);
  for (const lines of [base, [], [""], ["M0"], big, [...base, ...big]]) {
    const want = rustNow<number[]>("rules_check", { calls: [["haltLines", lines]] })?.[0];
    const got = rustNowRaw<number[]>("halt_lines_now", new TextEncoder().encode(lines.join("\n")));
    assert.deepEqual(got, want, `${lines.length} lines`);
  }
});
