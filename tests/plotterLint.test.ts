// Plotter G-code (src-tauri/src/plotter.rs) through the G-code check – runs with `npm test`.
// The sample is written by `UPDATE_FIXTURES=1 cargo test plotter` (gcode_sample_is_the_fixture) and checked there too.
import "./rustGen.ts"; // loads the WebAssembly (the G-code check runs only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { lintGcode, lintKindOf, lintSummary } from "../src/gcodeLint.ts";

const sample = readFileSync(new URL("./fixtures/plotter-sample.gcode", import.meta.url), "utf8");
const parts = sample.split(";----\n");

test("plotter G-code: no finding with the plotter rules (knife and pens)", () => {
  assert.equal(parts.length, 2);
  for (const g of parts) {
    assert.deepEqual(lintSummary(lintGcode(g, { kind: lintKindOf("plotter"), bedW: 600, bedH: 1000 })), {});
    assert.match(g, /^\(CNC Craft - plotter\)\nG21\nG90\nM5\nG0 Z3\n/);
    assert.match(g, /G0 Z3\nG0 X0 Y0\n\(End\)\nM2\n$/);
    // pen down only with feed, never a rapid with the pen down
    const lines = g.trim().split("\n");
    let down = false;
    for (const l of lines) {
      if (/^G1 Z-/.test(l)) { assert.match(l, /F\d/); down = true; }
      else if (/^G0 Z3$/.test(l)) down = false;
      else if (/^G0 /.test(l)) assert.equal(down, false, l);
    }
  }
  // pen change: stops with M0 after lifting
  assert.match(parts[1], /G0 Z3\nG0 X0 Y0\n\(Change pen: insert pen 2, then continue\)\nM0\n/);
});

test("plotter maps to rules without a tool to switch on; other modes unchanged", () => {
  assert.equal(lintKindOf("plotter"), "lathe");
  assert.equal(lintKindOf("mill"), "mill");
  assert.equal(lintKindOf("laser"), "laser");
  // the same G-code checked as a router would complain about the spindle – that is why plotters use their own mapping
  assert.ok(lintSummary(lintGcode(parts[0], { kind: "mill" }))["cut-spindle-off"]);
});
