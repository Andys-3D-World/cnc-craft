// Camera offset: TypeScript (src/camera/cameraOffset.ts, clampJog in src/jogLimit.ts) and Rust (src-tauri/src/cameraoffset.rs)
// must read and measure the offset, plan the drive to the crosshair (Z up first, then X/Y as a jog), check the arrival and
// place the crosshair in the picture the same way. Calls are [name, ...args]; the answers are pinned in
// tests/fixtures/cameraoffset-cases.json.gz; `cargo test same_camera_offset` runs the same calls in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/cameraOffsetRust.test.ts
import "./rustGen.ts"; // loads the WebAssembly (arc fitting runs only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import * as co from "../src/camera/cameraOffset.ts";
import { clampJog } from "../src/jogLimit.ts";

const file = new URL("./fixtures/cameraoffset-cases.json.gz", import.meta.url);
const json = (v: unknown) => JSON.parse(JSON.stringify(v === undefined ? null : v));

test("camera offset: pinned result for Rust (cameraoffset-cases.json.gz)", () => {
  const cases: [unknown[], unknown][] = [];
  const add = (call: unknown[], r: unknown) => cases.push([json(call), json(r)]);
  const fn = co as unknown as Record<string, (...a: any[]) => unknown>;
  const run = (name: string, ...args: unknown[]) => add([name, ...args], fn[name](...args));

  for (const v of [null, "", "12", " 12,5 ", "-3.14159", "1e3", "2001", "-2000", "2000.0004", "2000.0006", "abc", "12abc", ".5", "-,5", 5, 0, 1e300,
    true, [1], [1, 2], { a: 1 }, "Infinity", "-Infinity", "  ", "0x10", "1,2,3", "-0.0004", "0.0005", "1.0005", "1.2345e2", "1e-7", "+4", " 7 "]) run("parseOffsetValue", v);
  for (const x of [null, 0, 5, -1.5]) for (const y of [null, 0, 2]) run("offsetProblem", x, y);
  for (const [x, y] of [[40, -10], [0, 0], [-0.0004, 0.0004], [1.0005, -2.00049], [2000, -2000], [1e21, 1], [0.1 + 0.2, 1 / 3], [-12.3456, 7.0005]])
    run("zeroAtCrosshairCommand", { x, y });
  for (const [m, c] of [[[10, 20, -5], [50, 10, -5]], [[0, 0], [0, 0]], [[-100.0004, 3], [-100, 3.0006]], [[1.23456, 7.65432], [0.1, 0.2]], [[5], [1, 2]]])
    run("measureOffset", m, c);
  for (const [x, y] of [[0.03, 0.04], [0.049, 0], [0.05, 0], [2000, 0], [2000.001, 0], [0, -2001], [0, 0], [-40, 10]]) run("measureIsPlausible", { x, y });

  const bed0 = { w: 300, h: 200 };
  // Fahrt zum Fadenkreuz: Offsets × Lagen × oberste Höhe × Bett
  const offs = [[40, -10], [0, 0], [-30, 25.5], [0.0004, 0], [300, 0], [-300, 0], [12.34567, -0.0006]];
  const places: [number[], number[]][] = [
    [[-100, -50, -20], [10, 20, -1]],   // tief im Material
    [[-5, -5, -1], [200, 150, 10]],     // schon über der sicheren Höhe
    [[0, 0, 0], [0, 0, 0]],
    [[-250, -180, -3], [290, 190, 2]],  // nahe am Bettrand
    [[-10, -10, -2], [-5, 205, 1]],     // schon außerhalb des Betts
    [[1, 2], [3]]                       // unvollständig
  ];
  for (const [x, y] of offs) for (const [m, w] of places) for (const top of [null, -1, -30, 5]) for (const bed of [{ w: 300, h: 200 }, { w: 0, h: 200 }])
    run("drivePlan", { x, y }, m, w, 5, top, bed, 1500);
  for (const feed of [1499.5, 2.5, -2.5, 0, 0.4]) run("drivePlan", { x: 40, y: -10 }, [-100, -50, -20], [10, 20, -1], 5, null, { w: 300, h: 200 }, feed);
  for (const safe of [0, -3, 100]) run("drivePlan", { x: 40, y: -10 }, [-100, -50, -20], [10, 20, -1], safe, -2, { w: 300, h: 200 }, 1500);

  // Grenzfälle aus einer Fehlerprüfung: Ziel 0,5 mm über dem Bett, genau 0,02 mm daneben, $22 = 2, die Kürzung selbst
  run("drivePlan", { x: 5.5, y: 0 }, [-5, -190, -1], [295, 10, 2], 5, null, bed0, 1500);
  run("drivePlan", { x: 0, y: -10.5 }, [-5, -190, -1], [20, 10, 2], 5, null, bed0, 1500);
  run("hasArrived", [0.02, 0], [0, 0]);
  run("hasArrived", [0, -0.02], [0, 0]);
  for (const [pos, d] of [[[295, 10, 0], [10, 0, 0]], [[310, 10, 0], [5, 0, 0]], [[310, 10, 0], [-15, 0, 0]], [[5, 3, 0], [-10, -10, 1]], [[-5, -2, 0], [-3, 4, 0]],
    [[100, 100, 0], [0, 0, 5]], [[299.9999, 199.9999, 0], [0.0002, 0.0002, 0]], [[10, 10], [1e-4, -20]], [[1], [5, 5]]])
    for (const b of [bed0, { w: 0, h: 0 }]) add(["clampJog", pos, d, b], clampJog(pos, d, b));
  for (const [m, tg] of [[[10.02, 5], [10, 5]], [[10.021, 5], [10, 5]], [[10, 4.98], [10, 5]], [[10, 4.979], [10, 5]], [[1], [1, 2]], [[0, 0, 9], [0, 0]]])
    run("hasArrived", m, tg);
  for (const s of [{}, { $22: "2" }, { $22: "3" }, { $22: "1" }, { $22: "1", $27: "3" }, { $22: "1", $23: "4" }, { $22: "3", $23: "1", $27: "0.5" }, { $22: "0" }, { $22: "1", $27: "abc" },
    { $22: "1.9", $23: "5" }, { $22: "x" }, { $22: "1", $27: "-5" }, { $22: "4294967297" }, { $22: "1", $27: "1e400" }, { $22: " 1 ", $23: "3", $27: "2.5mm" }])
    add(["topZFromSettings", s], co.topZFromSettings({ get: (k: string) => (s as Record<string, string>)[k] }));
  for (const connected of [true, false]) for (const protocol of ["grbl", "marlin"]) for (const jobActive of [false, true])
    for (const state of ["Idle", "Alarm", "Run", "Hold:0"]) for (const otherBusy of [false, true])
      run("zeroBlockReason", { connected, protocol, jobActive, state, otherBusy });
  for (const v of [0.3, -0.7, 0.5, "0.25", "abc", null, true, [0.1], "1e-1", "Infinity", "-Infinity", 0.5000001, -0.2, " -0.3x"]) run("clampCentre", v);
  for (const cx of [0, 0.2, -0.35]) for (const cy of [0, -0.1, 0.45]) for (const r of [false, true]) for (const m of [false, true]) run("flipCentre", cx, cy, r, m);
  for (const v of [[640, 480, 1920, 1080], [100, 100, 0, 10], [100, 100, 10, -1], [300, 500, 640, 480], [0, 0, 10, 10], [1280, 720, 1280, 720]]) run("fittedRect", ...v);
  for (const [vw, vh, iw, ih] of [[640, 480, 1920, 1080], [300, 500, 640, 480], [100, 100, 0, 0]]) for (const r of [false, true]) for (const m of [false, true]) {
    for (const [cx, cy] of [[0, 0], [0.2, -0.1], [-0.5, 0.5]]) run("crosshairToPixel", cx, cy, vw, vh, iw, ih, r, m);
    for (const [px, py] of [[320, 240], [0, 0], [639, 479], [-50, 900], [10.5, 33.25]]) run("pixelToCrosshair", px, py, vw, vh, iw, ih, r, m);
  }

  assert.ok(cases.length >= 400, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/cameraOffsetRust.test.ts after a wanted change");
});
