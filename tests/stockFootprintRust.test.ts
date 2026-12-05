// Material plate: the footprint of a shape (cells it covers plus a margin; warning "lies on used area") now comes from Rust
// (src-tauri/src/stockgrid.rs, footprint_flat via WebAssembly). It must give the same cells in the same order as the
// TypeScript footprintCells in src/stockCore.ts: closed and open outlines, circles, rectangles, a line, a plate not at 0/0,
// a margin of 0 and a coarse grid.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { footprintCells, footprintRust, type Grid } from "../src/stockCore.ts";
import { createPolyline, createCircle, MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const grid = (w: number, h: number, cell: number, x = 0, y = 0): Grid => ({ cols: Math.ceil(w / cell), rows: Math.ceil(h / cell), cell, x, y });
const poly = (pts: [number, number][], closed = true) => ({ ...createPolyline(pts.map(([x, y]) => ({ x: x * PX, y: y * PX })), closed, "outside"), id: "p" });
const circ = (x: number, y: number, r: number) => ({ ...createCircle(x * PX, y * PX, r * PX, "inside"), id: "c" });

test("material plate: footprint of a shape from Rust equals the window's", () => {
  const shapes = [
    poly([[50, 50], [120, 50], [120, 110], [50, 110]]),
    poly([[10, 10], [200, 150], [40, 170]], false),
    poly([[0, 0], [60, 0], [60, 60], [30, 20], [0, 60]]),
    circ(150, 100, 33.3),
    circ(-5, 3, 12),
    { id: "r", type: "rect", x: 20 * PX, y: 30 * PX, w: 77.7 * PX, h: 41.2 * PX },
    { id: "l", type: "line", x: 5 * PX, y: 5 * PX, w: 250 * PX, h: 3 * PX },
  ];
  const grids = [grid(300, 200, 0.5), grid(300, 200, 2, -20, 15.5), grid(1200, 600, 1.3)];
  let n = 0;
  for (const g of grids) for (const s of shapes) for (const R of [0, 3.5, 8.25]) {
    const a = footprintCells(s, g, R), b = footprintRust(s, g, R);
    assert.ok(b, "Rust answered");
    assert.deepEqual(b, a, `${s.type} R=${R} cell=${g.cell}`);
    n++;
  }
  assert.equal(n, 63);
});
