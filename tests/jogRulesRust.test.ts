// Gamepad and hold-to-jog: the rules are only in Rust now (src-tauri/src/jogrules.rs; the window asks it in
// src/jogRulesRust.ts). The answers in tests/fixtures/jogrules-cases.json.gz were recorded from the former TypeScript
// (src/gamepadLogic.ts, src/holdJogLogic.ts, removed 9.12.2026); `cargo test same_jog_rules` and this test replay them
// through the WebAssembly build. Calls are [name, ...args].
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { jogRust } from "./camParts.ts";

const file = new URL("./fixtures/jogrules-cases.json.gz", import.meta.url);

test("jog rules: Rust (WebAssembly) gives the pinned answers (jogrules-cases.json.gz)", () => {
  const cases = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][];
  assert.ok(cases.length >= 600, "cases: " + cases.length);
  const names = new Set<string>();
  const bad: string[] = [];
  for (const [[name, ...args], want] of cases) {
    names.add(name as string);
    const got = jogRust(name as string)(...args);
    if (JSON.stringify(got ?? null) !== JSON.stringify(want)) bad.push(`${JSON.stringify([name, ...args]).slice(0, 160)} → ${JSON.stringify(got)} ≠ ${JSON.stringify(want)}`);
  }
  assert.deepEqual(bad, []);
  assert.ok(names.size >= 25, "rules covered: " + names.size);
});
