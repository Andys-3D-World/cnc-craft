// The live carve of the simulation in the browser runs as a Rust session inside the WebAssembly (src/sim/simCarveRemote.ts,
// WasmCarve; simcarve.rs with the browser's clock). Here a few programs are carved through that session in short steps
// – then back to the start and in one go – and the height grid must be exactly the one Rust makes in one go.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseGcodeProgram } from "../src/sim/gcodeParser.ts";
import { LiveCarve, type LiveCarveOptions } from "../src/sim/simCarve.ts";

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

test("live carve in the WebAssembly session: played in short steps, then back to the start and in one go = one go", () => {
  const drive = (c: LiveCarve, i: number, u: number) => { c.setTarget(i, u); for (let k = 0; k < 100000 && c.busy; k++) c.advance(1e9); };
  for (const [name, lines, o] of cases) {
    const p = parseGcodeProgram(lines);
    const one = LiveCarve.create(p, o)!, c = LiveCarve.create(p, o)!;
    assert.ok(one.remote && c.remote, name + ": Rust sessions attached");
    drive(one, p.n, 0);
    assert.ok(one.h.some(v => v !== 0), name + ": something carved");
    // played like the simulation (stops in the middle of moves press a little more there – the raster depends on the way)
    for (let i = 0; i < p.n; i++) drive(c, i, 0.5);
    // back to the start (no saved state there) and in one go: exactly the raster of one go
    drive(c, 0, 0);
    drive(c, p.n, 0);
    assert.ok(c.remote, name + ": still in Rust");
    let diff = 0;
    for (let k = 0; k < c.h.length; k++) if (c.h[k] !== one.h[k]) diff++;
    assert.equal(diff, 0, `${name}: cells differ`);
    assert.deepEqual(c.warnings.length >= one.warnings.length, true, name + " warnings kept");
    one.setRemote(null); c.setRemote(null);
  }
});
