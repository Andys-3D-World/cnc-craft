// Helper for the tests (not a test itself): generators whose TypeScript copy is deleted, calculated by Rust in the
// WebAssembly build (the same command and job as the dialogs send, src/dialogCalc.ts). npm test builds the file first.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { loadRustNow, rustNow } from "../src/wasm/rustNow.ts";
import type { BoxOptions, Panel } from "../src/box.ts";

assert.ok(await loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm – npm test builds it");

/** command + job → Rust's answer (fails the test when Rust gives none) */
export function rust<T>(cmd: string, args: unknown): T {
  const r = rustNow<T>(cmd, args);
  assert.ok(r !== null, `${cmd}: Rust answers`);
  return r as T;
}

/** box generator (boxgen.rs) */
export const boxPanels = (o: BoxOptions): Panel[] => rust<Panel[]>("box_check", { o });
