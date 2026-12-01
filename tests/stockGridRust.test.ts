// Material plate: TypeScript (src/stockCore.ts) and Rust (src-tauri/src/stockgrid.rs) must mark the same used cells after
// a job – cuts stamped with the cut width, mill moves above the surface left out, parts that fell out (fully enclosed)
// added, a stopped job only up to its line, a plate not at 0/0, cuts outside the plate – and find the same free spot for
// a selection (other shapes and used area as obstacles, a shape that only fits by its outline, no room at all).
// Pinned in fixtures/stockgrid-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test same_plate
import "./rustGen.ts"; // loads the WebAssembly (G-code is read for the simulation only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { encode, decode, type Grid } from "../src/stockCore.ts";
import { rustNow } from "../src/wasm/rustNow.ts";
import { createPolyline, createCircle, MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/stockgrid-cases.json.gz", import.meta.url);
const grid = (w: number, h: number, cell: number, x = 0, y = 0): Grid => ({ cols: Math.max(1, Math.ceil(w / cell)), rows: Math.max(1, Math.ceil(h / cell)), cell, x, y });
const rectG = (x0: number, y0: number, x1: number, y1: number, z = -3) => [`G0 X${x0} Y${y0}`, `G1 Z${z} F300`, `G1 X${x1} Y${y0} F800`, `G1 X${x1} Y${y1}`, `G1 X${x0} Y${y1}`, `G1 X${x0} Y${y0}`, "G0 Z5"];
// fixed ids (createPolyline/createCircle give random ones – the pinned file must not change from run to run)
let n = 0;
const poly = (pts: [number, number][], closed = true) => ({ ...createPolyline(pts.map(([x, y]) => ({ x: x * PX, y: y * PX })), closed, "outside"), id: "s" + ++n });
const circ = (x: number, y: number, r: number, mode: string) => ({ ...createCircle(x * PX, y * PX, r * PX, mode), id: "s" + ++n });
const rect = (x0: number, y0: number, x1: number, y1: number) => poly([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);

test("material plate: pinned result for Rust (stockgrid-cases.json.gz)", () => {
  const marks: { name: string; job: unknown; want: unknown }[] = [];
  const addM = (name: string, g: Grid, lines: string[], o: { width?: number; upTo?: number; mode?: string; before?: Uint8Array } = {}) => {
    const before = o.before ?? new Uint8Array(g.cols * g.rows);
    // marked only in Rust now (stockgrid.rs); the pinned answers were recorded when TypeScript (markUsed) did it too
    const job = JSON.parse(JSON.stringify({ grid: g, before: encode(before), text: lines.join("\n"), width: o.width ?? 3, upToLine: o.upTo ?? null, mode: o.mode ?? "mill" }));
    marks.push({ name, job, want: rustNow("stock_mark_check", { job }) });
  };
  const g = grid(300, 200, 0.5);
  addM("square cut, part falls out", g, ["G21 G90", "M3 S12000", ...rectG(50, 50, 120, 110), "M5"]);
  addM("open line only", g, ["G21 G90", "M3 S12000", "G0 X10 Y10", "G1 Z-2 F300", "G1 X200 Y150 F800", "G0 Z5", "M5"]);
  addM("cut above the surface", g, ["G21 G90", "M3 S12000", ...rectG(50, 50, 120, 110, 1), "M5"]);
  addM("wide cutter", g, ["G21 G90", "M3 S12000", ...rectG(10, 10, 60, 40)], { width: 8 });
  addM("stopped job", g, ["G21 G90", "M3 S12000", ...rectG(50, 50, 120, 110), ...rectG(150, 20, 250, 180), "M5"], { upTo: 9 });
  const pre = new Uint8Array(g.cols * g.rows); for (let r = 0; r < 40; r++) for (let c = 0; c < 80; c++) pre[r * g.cols + c] = 1;
  addM("on top of used area", g, ["G21 G90", "M3 S12000", ...rectG(20, 5, 60, 50), "M5"], { before: pre });
  addM("ring with an island", g, ["G21 G90", "M3 S12000", ...rectG(100, 50, 200, 150), ...rectG(130, 80, 170, 120), "M5"]);
  addM("cuts outside the plate", g, ["G21 G90", "M3 S12000", ...rectG(-20, -20, 40, 30), ...rectG(280, 180, 330, 230), "M5"]);
  addM("plate not at 0/0", grid(300, 200, 0.5, 40, 25), ["G21 G90", "M3 S12000", ...rectG(50, 50, 120, 110), "M5"]);
  addM("laser lines", grid(400, 300, 0.5), ["G21 G90", "M4 S0", "G0 X10 Y10", "G1 X100 Y10 S800 F3000", "G1 X100 Y80", "G0 X150 Y150", "G1 X300 Y150", "M5"], { width: 0.3, mode: "laser" });
  addM("plasma circle", grid(600, 600, 0.5), ["G21 G90", "G0 X200 Y300", "M3", "G2 X200 Y300 I100 J0 F2000", "M5"], { width: 1.5, mode: "plasma" });
  addM("big plate coarse cells", grid(1500, 1000, 1.3), ["G21 G90", "M3 S12000", ...rectG(100, 100, 900, 700), "M5"]);
  addM("no moves", g, ["G21 G90"]);
  const spots: { name: string; job: unknown; want: unknown }[] = [];
  const addS = (name: string, g: Grid, used: Uint8Array, selected: { shape: any; R: number }[], others: { shape: any; R: number }[]) => {
    // searched only in Rust now (stockgrid.rs); pinned when TypeScript (freeSpot) did it too
    const job = JSON.parse(JSON.stringify({ grid: g, used: encode(used), selected, others }));
    spots.push({ name, job, want: rustNow("free_spot_check", { job }) });
  };
  const g2 = grid(300, 200, 1);
  const empty = new Uint8Array(g2.cols * g2.rows);
  const used2 = new Uint8Array(g2.cols * g2.rows); for (let r = 0; r < 120; r++) for (let c = 0; c < 140; c++) used2[r * g2.cols + c] = 1;
  addS("empty plate", g2, empty, [{ shape: rect(100, 100, 150, 130), R: 8 }], []);
  addS("next to used area", g2, used2, [{ shape: rect(10, 10, 60, 40), R: 8 }], []);
  addS("between other shapes", g2, empty, [{ shape: rect(0, 0, 40, 30), R: 6 }], [{ shape: rect(0, 0, 80, 200), R: 6 }, { shape: rect(120, 0, 300, 120), R: 6 }]);
  addS("L-shaped part into a corner", g2, used2, [{ shape: poly([[0, 0], [100, 0], [100, 20], [20, 20], [20, 100], [0, 100]]), R: 4 }], []);
  addS("circle", g2, used2, [{ shape: circ(50, 50, 20, "outside"), R: 5 }], []);
  addS("two selected", g2, used2, [{ shape: rect(0, 0, 20, 20), R: 4 }, { shape: rect(30, 0, 50, 20), R: 4 }], []);
  addS("no room", g2, used2, [{ shape: rect(0, 0, 250, 150), R: 8 }], []);
  addS("too big for the plate", g2, empty, [{ shape: rect(0, 0, 400, 50), R: 2 }], []);
  addS("open line", g2, used2, [{ shape: poly([[0, 0], [60, 30]], false), R: 3 }], [{ shape: circ(200, 160, 15, "inside"), R: 3 }]);
  addS("nothing selected", g2, used2, [], []);
  const codes = [["0", 10], ["3,4,3", 10], ["0,5,5", 10], ["2,3", 4], ["", 3], ["1,x,2", 6]].map(([text, len]) => ({ text, len, back: encode(decode(text as string, len as number)) }));
  assert.ok(marks.length >= 10 && spots.length >= 8);
  const out = JSON.stringify({ marks, spots, codes }) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
