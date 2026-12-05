import "./rustGen.ts"; // loads the WebAssembly
// Machine type per bed (src/editor/beds.ts): the types are read from the project file only in Rust
// (src-tauri/src/bedmode.rs, `cargo test bedmode` has the same cases). Old files without a type per bed give every bed
// the file's machineMode; nesting spills parts only onto the next bed of the same type.
import { test } from "node:test";
import assert from "node:assert/strict";
import { rust } from "./rustGen.ts";
import { MODES } from "../src/machineMode.ts";

test("old project file: every bed takes the file's machine type", () => {
  const list = [{ name: "", done: false, n: 3 }, { name: "B", done: true, n: 0 }];
  assert.deepEqual(rust("bed_modes_clean", { list, n: 2, fallback: "laser" }), ["laser", "laser"]);
  assert.deepEqual(rust("bed_modes_clean", { list: null, n: 1, fallback: "lathe" }), ["lathe"]);
});

test("each bed keeps its own type; unknown types fall back", () => {
  const list = [{ mode: "laser" }, { mode: "plotter" }, { mode: "mill" }, { mode: "lathe" }, { mode: "plasma" }, { mode: "router" }, {}];
  assert.deepEqual(rust("bed_modes_clean", { list, n: 7, fallback: "mill" }), ["laser", "plotter", "mill", "lathe", "plasma", "mill", "mill"]);
  assert.deepEqual(rust("bed_modes_clean", { list: [{ mode: 3 }], n: 2, fallback: "nonsense" }), ["mill", "mill"]);
});

test("Rust knows the same machine types as the window", () => {
  const list = MODES.map(mode => ({ mode }));
  assert.deepEqual(rust("bed_modes_clean", { list, n: MODES.length, fallback: "x" }), MODES);
});

test("next bed of the same type (nesting overflow), -1 = make a new bed", () => {
  const modes = ["laser", "plotter", "mill", "laser", "plasma", "laser"];
  assert.equal(rust("bed_next_same", { modes, from: 0 }), 3);
  assert.equal(rust("bed_next_same", { modes, from: 3 }), 5);
  assert.equal(rust("bed_next_same", { modes, from: 5 }), -1);
  assert.equal(rust("bed_next_same", { modes, from: 1 }), -1);
  assert.equal(rust("bed_next_same", { modes: ["mill", "mill"], from: 0 }), 1);
});
