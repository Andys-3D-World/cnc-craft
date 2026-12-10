// Helper for the tests (not a test itself): wrap a simulation program around the rotary part with Rust (rotarysim.rs
// in WebAssembly) – the TypeScript copy is deleted. npm test builds public/wasm/cnc_core.wasm first.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { loadRustNow } from "../src/wasm/rustNow.ts";
import { wrapFromRust } from "../src/sim/rotarySimRust.ts";
import type { SimProgram } from "../src/sim/gcodeParser.ts";
import type { WrapSimOpts } from "../src/sim/rotarySimRust.ts";

assert.ok(await loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm – npm test builds it");

export function wrapSimProgram(p: SimProgram, R: number, mode: "surface" | "a", o: WrapSimOpts = {}): SimProgram {
  const r = wrapFromRust(p, R, mode, o);
  assert.ok(r, "Rust wraps the program");
  return r!;
}
