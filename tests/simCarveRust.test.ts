// Live material removal in the simulation – computed only in Rust (src-tauri/src/simcarve.rs; here the WebAssembly
// session that LiveCarve.create attaches). The pinned summaries in fixtures/simcarve-cases.json.gz were recorded when
// the window (src/sim/simCarve.ts) still carved itself: the same height raster bit for bit and the same warnings (rapid
// or spindle off in the material, shank, holder) when the program is carved from the start up to a point – mill with
// every tool shape, laser with power and speed, plasma, rotary round, square, polygon and cone. `cargo test simcarve`
// compares the same cases.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { parseGcodeProgram } from "../src/sim/gcodeParser.ts";
import { LiveCarve, type LiveCarveOptions } from "../src/sim/simCarve.ts";
import { wrapSimProgram } from "./rustWrap.ts";
import { liveCarveBody, liveCarveSummary } from "../src/sim/simCarveRust.ts";
import { refRadius, type RotaryStock } from "../src/rotaryStock.ts";

const file = new URL("./fixtures/simcarve-cases.json.gz", import.meta.url);
const tool = (type: string, diameter: number, more: any = {}) => ({ type, diameter, shankDia: diameter, fluteLen: 3 * diameter, length: 38, flutes: 2, helix: "up", angle: 0, tipDia: 0, cornerR: 0, ...more });
const TOOLS: Record<string, any> = {
  end3: tool("endmill", 3), end6: tool("endmill", 6, { shankDia: 8, fluteLen: 6 }), ball: tool("ball", 4), v60: tool("vbit", 6, { angle: 60, tipDia: 0.2 }),
  bull: tool("bullnose", 6, { cornerR: 1 }), drill: tool("drill", 2.5, { angle: 118 }), taper: tool("taper", 3.175, { angle: 10, tipDia: 0.5 }), tiny: tool("endmill", 0.4, { fluteLen: 0.8 }),
};

const pocket = ["G21", "G90", "M3 S12000", "G0 Z3", "G0 X0 Y0", "G1 Z-1.5 F300", "G1 X20 F800", "G1 Y12", "G1 X0", "G1 Y0", "G1 Z-3", "G2 X10 Y6 I5 J3", "G0 Z3", "M5"];
const rapidIn = ["G21", "G90", "M3 S10000", "G0 X0 Y0 Z2", "G1 Z-2 F200", "G1 X15 F600", "G0 X30 Y5", "G0 Z-1", "G0 X40", "M5", "G1 X50 Y5", "G0 Z5"];
const deep = ["G21", "G90", "M3", "G0 X0 Y0 Z1", "G1 Z-14 F100", "G1 X20 F300", "G1 Y20", "G0 Z5"];
const twoTools = ["G21", "G90", "M3", "G0 X0 Y0 Z1", "G1 Z-2 F200", "G1 X25 F600", "G0 Z5", "M6 T2 (V-bit)", "M3", "G0 X5 Y5", "G1 Z-1 F200", "G1 X20 Y10", "G0 Z5", "M0", "G0 X0 Y15", "G1 Z-0.5 F300", "G1 X30", "G0 Z5"];
const laser = ["G21", "G90", "M4 S0", "G0 X0 Y0", "G1 X20 S800 F1500", "G1 Y10 S400", "G1 X0 S1000 F600", "G1 Y0 S0", "G0 X5 Y5", "G1 X15 Y5 S600 F3000", "G1 X15 Y5 S600 F3000", "(S999 comment) G1 X5 Y8", "G1 X5 Y2 ; S1 tail", "M5"];
const plasma = ["G21", "G90", "G0 X0 Y0", "M3", "G1 X40 F1500", "G1 Y20", "G1 X0", "G1 Y0", "M5", "G0 X10 Y5", "M3", "G2 X20 Y5 I5 J0 F1200", "M5"];

const cases: unknown[] = [];
function add(name: string, lines: string[], o: LiveCarveOptions, targets: [number, number][] = [], wrap?: { R: number; mode: "surface" | "a"; stock: RotaryStock; along?: "x" | "y" }) {
  let p = parseGcodeProgram(lines);
  if (wrap) p = wrapSimProgram(p, wrap.R, wrap.mode, { stock: wrap.stock, along: wrap.along });
  for (const t of [...targets, [p.n, 0] as [number, number]]) {
    const c = LiveCarve.create(p, o);
    const body = liveCarveBody(p, o, t);
    assert.ok(body, name);
    let want: unknown = null;
    if (c) { c.setTarget(t[0], t[1]); while (c.busy) c.advance(1e9); want = liveCarveSummary(c, o); }
    cases.push({ name: `${name} → ${t[0]}/${t[1]}`, body: Buffer.from(body!).toString("base64"), want });
  }
}

test("live carve: pinned result for Rust (simcarve-cases.json.gz)", () => {
  for (const k of ["end3", "end6", "ball", "v60", "bull", "drill", "taper", "tiny"]) add(`pocket ${k}`, pocket, { tools: [TOOLS[k]], thickness: 6 }, k === "end3" ? [[3, 0.5], [6, 0], [8, 0.25]] : []);
  add("pocket no tool", pocket, { tools: [], thickness: 6 });
  // lange Bahnen werden in Stücken gerechnet: die Länge muss genau wie im Fenster sein (Fund aus Andreas' Log – Rust
  // zog die 32-Bit-Werte voneinander ab und erst dann genauer, die Stücke begannen leicht anders)
  const longCut = ["G21", "G90", "M3", "G0 Z5", "G0 X38.520 Y78.652", "G1 Z-1.500 F300", "G1 X107.024 Y78.652", "G1 X107.024 Y80.232", "G1 X38.520 Y80.232",
    "G1 X38.520 Y141.873 Z-1.731", "G1 X97.113 Y141.873", "G0 Z5", "M5"];
  add("long cuts with a V-bit", longCut, { tools: [tool("vbit", 10, { angle: 90, tipDia: 0.2, shankDia: 6, fluteLen: 0, length: 40 })], thickness: 12, stock: { w: 205, h: 280 } }, [[6, 0.5], [7, 0]]);
  add("long cuts with an end mill", longCut, { tools: [TOOLS.end3], thickness: 12 });
  add("pocket on a plate", pocket, { tools: [TOOLS.end3], thickness: 6, stock: { x: -5, y: -5, w: 40, h: 30 } });
  add("pocket on a big plate", pocket, { tools: [TOOLS.end3], thickness: 6, stock: { w: 2000, h: 1500 } });
  add("rapids in material", rapidIn, { tools: [TOOLS.end3], thickness: 10 });
  add("deep: shank and holder", deep, { tools: [TOOLS.tiny], thickness: 20 });
  add("deep end6", deep, { tools: [TOOLS.end6], thickness: 20 });
  add("two tools", twoTools, { tools: [TOOLS.end3, TOOLS.v60, TOOLS.ball], thickness: 5 });
  add("nothing below zero", ["G21", "G0 X0 Y0 Z5", "G1 X10 F100"], { tools: [TOOLS.end3], thickness: 5 });
  // edge cases: a tool without diameter, a necked tool, cutting below the material, slow laser passes over the same line,
  // laser timing with acceleration, power scale below 1
  add("no diameter", pocket, { tools: [tool("endmill", 0)], thickness: 6 });
  add("necked tool deep", deep, { tools: [tool("endmill", 6, { shankDia: 4, fluteLen: 5, length: 30 })], thickness: 20 });
  add("through the bottom", deep, { tools: [TOOLS.end3], thickness: 5 });
  add("laser slow passes", ["G21", "G90", "M4", "G0 X0 Y0", "G1 X10 S1000 F10", "G1 X0", "G1 X10", "G1 X0 F3", "M5"], { kind: "laser", tools: [], thickness: 3 });
  add("laser sMax 0.5", laser, { kind: "laser", tools: [], thickness: 3, sMax: 0.5 });
  {
    const motion = { accel: [500, 500, 200], maxRate: [6000, 6000, 1000], junctionDev: 0.01, lookahead: 16 };
    const p = parseGcodeProgram(laser, { motion });
    const o = { kind: "laser" as const, tools: [], thickness: 3 };
    const c = LiveCarve.create(p, o)!;
    c.setTarget(p.n, 0); while (c.busy) c.advance(1e9);
    cases.push({ name: "laser with acceleration", body: Buffer.from(liveCarveBody(p, o, [p.n, 0])!).toString("base64"), want: liveCarveSummary(c, o) });
  }
  for (const sMax of [1000, 255]) add(`laser sMax ${sMax}`, laser, { kind: "laser", tools: [], thickness: 3, sMax, beam: 0.2 }, [[4, 0.5]]);
  add("laser thin beam", laser, { kind: "laser", tools: [], thickness: 1, beam: 0.05 });
  add("plasma", plasma, { kind: "plasma", tools: [], thickness: 4, kerf: 1.6 }, [[5, 0.3]]);
  // rotary: drawing on the surface and programs with A
  const round: RotaryStock = { shape: "round", diameter: 30, width: 0, height: 0, sides: 4, flats: 0, d0: 0, d1: 0, coneLen: 1 };
  const C = Math.PI * 30;
  const wrapLines = ["G21", "G90", "M3", "G0 X5 Y0 Z1", "G1 Z-1 F200", `G1 Y${C / 2} F600`, "G1 X25", "G1 Y0", "G0 Z3"];
  add("rotary round surface", wrapLines, { tools: [TOOLS.end3], thickness: 15 }, [], { R: refRadius(round), mode: "surface", stock: round });
  add("rotary round along y", wrapLines, { tools: [TOOLS.ball], thickness: 15 }, [], { R: refRadius(round), mode: "surface", stock: round, along: "y" });
  const aLines = ["G21", "G90", "M3", "G0 X0 Y0 Z1 A0", "G1 Z-1 F200", "G1 X20 A90 F600", "G0 Z2", "G0 A180", "G1 Z-0.5", "G1 X40", "G0 Z3",
    "G0 X10 Y13", "G1 Z-0.5", "G1 X30 Y14", "G1 A230 Z-0.4", "G0 Z3", "G0 X45 A0", "G1 Z0.5", "G1 X48", "G0 Z3"];   // near a face edge, cutting while turning, just above 0
  for (const st of [round, { ...round, shape: "rect", width: 30, height: 20 } as RotaryStock, { ...round, shape: "poly", sides: 6, flats: 26 } as RotaryStock, { ...round, shape: "cone", d0: 30, d1: 20, coneLen: 50 } as RotaryStock])
    add(`rotary ${st.shape} A`, aLines, { tools: [TOOLS.end3], thickness: 15 }, [], { R: refRadius(st), mode: "a", stock: st });
  add("rotary cone surface", wrapLines, { tools: [TOOLS.v60], thickness: 15 }, [], { R: 15, mode: "surface", stock: { ...round, shape: "cone", d0: 30, d1: 20, coneLen: 50 } });
  add("rotary laser", wrapLines.map(l => l.replace("M3", "M4 S700")), { kind: "laser", tools: [], thickness: 2 }, [], { R: 15, mode: "surface", stock: round });
  assert.ok(cases.length >= 30 && (cases as any[]).some(c => c.want?.warnings?.length));
  // the window's raster is filled by Rust now; the pinned summaries were recorded when the window still carved itself.
  // Compared without "touched" (laser/plasma: which move last hit a cell – an inner list of the window's former carving)
  const strip = (list: any[]) => list.map(c => ({ ...c, want: c.want && { ...c.want, touched: undefined } }));
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString());
  assert.deepEqual(strip(JSON.parse(JSON.stringify(cases))), strip(pinned));
});

test("live carve: a target at the end of a move comes to rest (end of the simulation)", () => {
  // Die Simulation setzt am Ende „letzte Bewegung, 100 %“; die Rechnung steht danach bei „nächste Bewegung, 0 %“.
  // Früher galt das als „zu weit“: neu ab dem Zwischenstand, nie fertig („Material wird berechnet … 0 %“ blieb stehen)
  const p = parseGcodeProgram(pocket), o: LiveCarveOptions = { tools: [TOOLS.end3], thickness: 6 };
  const whole = LiveCarve.create(p, o)!;
  whole.setTarget(p.n, 0);
  while (whole.busy) whole.advance(1e9);
  for (const k of [p.n - 1, 4, 0]) {
    const c = LiveCarve.create(p, o)!;
    c.setTarget(k, 1);
    let frames = 0;
    while (c.busy && frames < 50) { c.advance(1e9); frames++; }
    assert.equal(c.busy, false, `move ${k} at 100 %: still busy after ${frames} rounds`);
    const ref = LiveCarve.create(p, o)!;
    ref.setTarget(k + 1, 0);
    while (ref.busy) ref.advance(1e9);
    assert.deepEqual(Array.from(c.h), Array.from(ref.h), `move ${k} at 100 % is the same as the start of the next`);
  }
  // played to the end like the simulation, then the end as positionAt gives it: done, and the same as in one go
  const played = LiveCarve.create(p, o)!;
  for (let i = 0; i < p.n; i++) { played.setTarget(i, 0.5); while (played.busy) played.advance(1e9); }
  played.setTarget(p.n - 1, 1);
  let rounds = 0;
  while (played.busy && rounds < 50) { played.advance(1e9); rounds++; }
  assert.equal(played.busy, false, "end of the simulation: done");
});


// Die App schickt die Zeilen als Text hinter den Zahlen (linesAsText): dieselbe Sitzung, Schritt für Schritt dasselbe Material
test("live carve body with the lines as text = with the lines as a list", async () => {
  const { rustNowRaw, rustNowBin, rustNow } = await import("../src/wasm/rustNow.ts");
  const prog = ["G21", "G90", "M3 S10000", "G0 X0 Y0 Z2", "G1 Z-2 F200", "G1 X15 F600", "(T2 ü) M6 T2", "G1 Y12", "G0 Z5", "M0", "G1 X3 Y3 Z-1", "G0 Z5", "M5"];
  for (const [lines, o] of [[prog, { tools: [], thickness: 6 }], [["G21", "G90", "M4 S0", "G0 X0 Y0", "G1 X20 S800 F1500", "G1 Y10 S400 ; S9", "G1 X0 S1000 F600"], { kind: "laser", tools: [], thickness: 3 }]] as [string[], LiveCarveOptions][]) {
    const p = parseGcodeProgram(lines);
    const run = (text: boolean) => {
      const open = rustNowRaw<{ id: number | null }>("live_carve_open", liveCarveBody(p, o, [0, 0], undefined, text)!);
      assert.ok(open && open.id !== null);
      const out: string[] = [];
      for (let k = 0; k < 50; k++) {
        const r = rustNowBin("live_carve_step", new TextEncoder().encode(JSON.stringify({ id: open!.id, i: p.n, u: 0, ms: 1e9 })));
        assert.ok(r);
        out.push(JSON.stringify(r!.head), Buffer.from(r!.body).toString("base64"));
        if (!r!.head?.busy) break;
      }
      rustNow("live_carve_close", { id: open!.id });
      return out;
    };
    assert.deepEqual(run(true), run(false), lines[2]);
  }
});
