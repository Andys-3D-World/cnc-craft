// Camera math (mapping the bed onto the camera picture, the lens correction, the G-code of the marks) is only in Rust
// (src-tauri/src/cameramath.rs; the window asks it in src/camera/cameraRust.ts). The answers in
// tests/fixtures/cameramath-cases.json.gz were recorded from the former TypeScript (src/camera/cameraMath.ts, removed
// 9.12.2026); `cargo test same_camera_math` and this test replay them through the WebAssembly build.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { rustNow } from "../src/wasm/rustNow.ts";

const file = new URL("./fixtures/cameramath-cases.json.gz", import.meta.url);

test("camera math: Rust (WebAssembly) gives the pinned answers (cameramath-cases.json.gz)", () => {
  const cases = JSON.parse(gunzipSync(readFileSync(file)).toString()) as { name: string; job: { op: string }; want: unknown }[];
  assert.ok(cases.length >= 20, "cases: " + cases.length);
  const bad = cases.filter(c => JSON.stringify(rustNow("camera_check", { job: c.job })) !== JSON.stringify(c.want)).map(c => c.name);
  assert.deepEqual(bad, []);
  for (const op of ["homography", "marks", "lens"]) assert.ok(cases.some(c => c.job.op === op), op);
});
