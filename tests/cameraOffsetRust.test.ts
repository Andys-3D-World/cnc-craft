// Camera offset: reading and measuring the offset, planning the drive to the crosshair (Z up first, then X/Y as a jog),
// checking the arrival and placing the crosshair are only in Rust now (src-tauri/src/cameraoffset.rs; the window asks it
// in src/camera/cameraOffsetRust.ts). The answers in tests/fixtures/cameraoffset-cases.json.gz were recorded from the
// former TypeScript (src/camera/cameraOffset.ts, src/jogLimit.ts, removed 9.12.2026); `cargo test same_camera_offset`
// and this test replay them through the WebAssembly build. Calls are [name, ...args].
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { camRust } from "./camParts.ts";

const file = new URL("./fixtures/cameraoffset-cases.json.gz", import.meta.url);

test("camera offset: Rust (WebAssembly) gives the pinned answers (cameraoffset-cases.json.gz)", () => {
  const cases = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][];
  assert.ok(cases.length >= 400, "cases: " + cases.length);
  const names = new Set<string>();
  const bad: string[] = [];
  for (const [[name, ...args], want] of cases) {
    names.add(name as string);
    const got = camRust(name as string)(...args);
    if (JSON.stringify(got ?? null) !== JSON.stringify(want)) bad.push(`${JSON.stringify([name, ...args]).slice(0, 160)} → ${JSON.stringify(got)} ≠ ${JSON.stringify(want)}`);
  }
  assert.deepEqual(bad, []);
  assert.ok(names.size >= 15, "calculations covered: " + names.size);
});
