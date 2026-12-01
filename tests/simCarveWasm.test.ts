// The live carve of the simulation in the browser runs as a Rust session inside the WebAssembly (src/sim/simCarveRemote.ts,
// WasmCarve; simcarve.rs with the browser's clock). Here a few programs are carved through that session in short steps
// – also jumping back – and the height grid must be exactly the one the window's own LiveCarve makes.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseGcodeProgram } from "../src/sim/gcodeParser.ts";
import { LiveCarve, type LiveCarveOptions } from "../src/sim/simCarve.ts";
import { carveInRust } from "../src/sim/simCarveRemote.ts";

const tool = (type: string, diameter: number, more: any = {}) => ({ type, diameter, shankDia: diameter, fluteLen: 3 * diameter, length: 38, flutes: 2, helix: "up", angle: 0, tipDia: 0, cornerR: 0, ...more });
const pocket = ["G21", "G90", "M3 S12000", "G0 Z3", "G0 X0 Y0", "G1 Z-1.5 F300", "G1 X20 F800", "G1 Y12", "G1 X0", "G1 Y0", "G1 Z-3", "G2 X10 Y6 I5 J3", "G0 Z3", "M5"];
const twoTools = ["G21", "G90", "M3", "G0 X0 Y0 Z1", "G1 Z-2 F200", "G1 X25 F600", "G0 Z5", "M6 T2 (V-bit)", "M3", "G0 X5 Y5", "G1 Z-1 F200", "G1 X20 Y10", "G0 Z5", "M0", "G0 X0 Y15", "G1 Z-0.5 F300", "G1 X30", "G0 Z5"];
const laser = ["G21", "G90", "M4 S0", "G0 X0 Y0", "G1 X20 S800 F1500", "G1 Y10 S400", "G1 X0 S1000 F600", "G1 Y0 S0", "M5"];
const plasma = ["G21", "G90", "G0 X0 Y0", "M3", "G1 X40 F1500", "G1 Y20", "G1 X0", "G1 Y0", "M5"];

const cases: [string, string[], LiveCarveOptions][] = [
  ["pocket", pocket, { kind: "mill", tools: [tool("endmill", 3)], thickness: 6, stock: null, sMax: 1000, kerf: 1.5 } as any],
  ["two tools", twoTools, { kind: "mill", tools: [tool("endmill", 3), tool("vbit", 6, { angle: 60, tipDia: 0.2 })], thickness: 6, stock: null, sMax: 1000, kerf: 1.5 } as any],
  ["laser", laser, { kind: "laser", tools: [], thickness: 3, stock: null, sMax: 1000, kerf: 1.5 } as any],
  ["plasma", plasma, { kind: "plasma", tools: [], thickness: 2, stock: null, sMax: 1000, kerf: 1.5 } as any],
];

test("live carve in the WebAssembly session gives the window's height grid, also in short steps and after jumping back", () => {
  for (const [name, lines, o] of cases) {
    const p = parseGcodeProgram(lines);
    const mine = LiveCarve.create(p, o)!, rust = LiveCarve.create(p, o)!;
    assert.ok(mine && rust, name);
    carveInRust(rust, p, o);
    assert.ok(rust.remote, name + ": session opened");
    const drive = (c: LiveCarve, i: number, u: number) => { c.setTarget(i, u); for (let k = 0; k < 100000 && c.busy; k++) c.advance(1e9); };
    // plasma: the heat of the torch depends on the pieces it is worked out in (the window itself gives other cells when it
    // stops in between); after jumping back Rust and the window start again from different saved states, so for plasma
    // only the forward steps are compared (the app has always used this same Rust session)
    const targets: [number, number][] = [[Math.floor(p.n / 2), 0.4], [p.n, 0], ...(o.kind === "plasma" ? [] : [[1, 0.5], [p.n, 0]] as [number, number][])];
    for (const [step, [i, u]] of targets.entries()) {
      drive(mine, i, u); drive(rust, i, u);
      assert.equal(rust.remote !== null, true, name + ": still in Rust");
      let diff = 0;
      for (let k = 0; k < mine.h.length; k++) if (mine.h[k] !== rust.h[k]) diff++;
      assert.equal(diff, 0, `${name} step ${step} at ${i}/${u}: cells differ`);
      assert.deepEqual(rust.warnings, mine.warnings, name + " warnings");
    }
    rust.setRemote(null);
  }
});
