// Lengths and units: TypeScript (src/units.ts) and Rust (src-tauri/src/units.rs) must read typed lengths and write numbers
// the same way. This test pins the TypeScript answers in tests/fixtures/units-cases.json.gz; `cargo test same_units` runs
// the same calls in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/unitsRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { unitsCall } from "./unitsCall.ts";
import { rustNow } from "../src/wasm/rustNow.ts";
import "./rustGen.ts";

const file = new URL("./fixtures/units-cases.json.gz", import.meta.url);

test("units: pinned result for Rust (units-cases.json.gz)", () => {
  const calls: unknown[][] = [];
  const texts = ["", "  ", "12", "12.5", "12,5", "-3", "+4", ".5", ",25", "7.", "1/4", "1 1/2", "1-1/2", "-1-3/4", "3/0", "11/2", "1 2 3/4", " 2 / 3 ",
    "0.25in", "0.25 in", "1/2\"", "2″", "3''", "6mm", "6 MM", "2cm", "1 inch", "2 Zoll", "5zoll", "1e3", "0x10", "abc", "12mmx", "--1", "1,2,3", "12.5.1",
    "1 1/2 in", "12 cm", " 7 mm", "99999999999999999999", "-0", "0.0000004", "1/3", "2.54", "25.4"];
  for (const t of texts) for (const u of ["mm", "in"]) {
    calls.push(["parseLen", t, u], ["fieldToMm", t, u]);
  }
  for (const v of [0, 1, -1, 2.54, 25.4, 0.1, 12.345678, 1e-7, -0.0000004, 123456789.123, 1e21, NaN, Infinity, -Infinity, 0.5, 1.005, 2.675])
    for (const u of ["mm", "in"]) for (const d of [0, 1, 2, 3, 4]) calls.push(["fmtLen", v, d, u], ["fmtLenShort", v, d, u]);
  for (const v of [0, 3, 3.175, 6.35, 12.7, 0.1, 100.004, 1234.5]) for (const u of ["mm", "in"]) calls.push(["fmtDia", v, u], ["fmtLong", v * 1000, u], ["fmtFeed", v * 100, 0, u], ["fmtFeed", v, 2, u]);
  for (const v of [0, 1, -1, 2.54, 0.1 + 0.2, 1e-7, -0.0000004, NaN, Infinity, 1234.5678901]) calls.push(["mmText", v]);
  for (const s of ["", " ", "25.4", "12.7", "1", "abc", "0x10", " 3 ", "1e2", "Infinity", "-5.08"]) for (const u of ["mm", "in"]) calls.push(["mmToField", s, u]);
  for (const v of [1, 0.5, 0.1, 10, 100, 0, -2, NaN, 0.01, 2.5, 5, 25.4, 1000]) calls.push(["inchStep", v]);
  for (const v of ["1", "0", " 1 ", "1.0", "", "  ", "x", null, undefined, 1, true]) calls.push(["reportsInches", v]);
  for (const v of [0, 0.05, 0.1, 0.5, 1, 5, 10, 25.4, 50, 100, 1000]) for (const u of ["mm", "in"]) calls.push(["jogStepIndex", v, u]);
  for (const v of ["600", "12,5", "3", "0", "-2", "−7,25", "+1.5", "0.001", "1000", "25.4", "2.54", "254", "0,1", "1.", "a", "1e3", 12.5, 0.2, "100000"]) calls.push(["convertNumberText", v]);
  // NaN und Unendlich gehen nicht durch JSON (werden null) – die App schickt nur getippten Text
  // reading typed lengths lives only in Rust: the pinned answer stays, and Rust (WebAssembly) must give it here too
  const pinned = new Map<string, unknown>((JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][]).map(([c, r]) => [JSON.stringify(c), r]));
  const fromPin = (c: unknown[]) => {
    const k = JSON.stringify(c);
    assert.ok(pinned.has(k), "no pinned answer: " + k);
    assert.equal(JSON.stringify(rustNow<unknown[]>("units_check", { calls: [c] })?.[0]), JSON.stringify(pinned.get(k)), k); // JSON: -0 is 0
    return pinned.get(k);
  };
  const cases = calls.filter(c => c.every(a => typeof a !== "number" || Number.isFinite(a))).map(c => [c, c[0] === "parseLen" || c[0] === "fieldToMm" ? fromPin(c) : unitsCall(c) ?? null]);
  assert.ok(cases.length >= 200, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/unitsRust.test.ts after a wanted change");
});
