// Milling programs around finished toolpaths (photo V-carve, mouldings): the frame – heading, tool, G21/G90/G17,
// safe height, spindle on and wait, spindle off, park, end – now comes from Rust (src-wasm/facing.rs, command
// gc_wrap). It must be the same text as the former TypeScript calculation (pinned in fixtures/gcwrap-pinned.json.gz): comment texts of all seven languages, heading
// values in their order (also ones that contain another placeholder), odd tool names, diameters and speeds that
// round, M3 and M4, empty and long toolpaths.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { wrapProgram, type WrapJob } from "../src/gcWrap.ts";
import { pinned } from "./pinned.ts";

test("program frame from Rust equals the window's", () => {
  // jobs and answers pinned together (fixtures/gcwrap-pinned.json.gz)
  const P = pinned<{ j: WrapJob; g: string }[]>("gcwrap");
  for (const { j, g } of P) assert.equal(wrapProgram(j), g, JSON.stringify(j).slice(0, 400));
  assert.ok(P.length >= 3000);
});
