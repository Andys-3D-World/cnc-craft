// Camera math: TypeScript (src/camera/cameraMath.ts) and Rust (src-tauri/src/cameramath.rs) must give the same result.
// This test pins the TypeScript answers in tests/fixtures/cameramath-cases.json.gz; `cargo test same_camera_math` runs
// the same jobs in Rust and compares them. After a wanted change: UPDATE_FIXTURES=1 node --test tests/cameraRust.test.ts
import "./rustGen.ts"; // loads the WebAssembly (arc fitting runs only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { homographySummary, lensSummary } from "../src/camera/cameraRust.ts";
import { markPositions } from "../src/camera/cameraMath.ts";
import { rustNow } from "../src/wasm/rustNow.ts";

const file = new URL("./fixtures/cameramath-cases.json.gz", import.meta.url);
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v));
type P2 = [number, number];

test("camera math: pinned result for Rust (cameramath-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  const ho = (name: string, src: P2[], dst: P2[]) => add("homography: " + name, { op: "homography", src, dst }, homographySummary(src, dst));
  const bed: P2[] = [[60, 45], [340, 45], [340, 255], [60, 255]];
  ho("camera straight above", bed, [[-1.1, 0.8], [1.1, 0.8], [1.1, -0.8], [-1.1, -0.8]]);
  ho("camera at an angle", bed, [[-0.9, 0.62], [1.2, 0.71], [0.95, -0.66], [-0.71, -0.58]]);
  ho("clicks in the other order", bed, [[-1.1, 0.8], [-1.1, -0.8], [1.1, -0.8], [1.1, 0.8]]);
  ho("crossed clicks", bed, [[-1.1, 0.8], [1.1, -0.8], [1.1, 0.8], [-1.1, -0.8]]);
  ho("three on a line", bed, [[-1, 0], [0, 0], [1, 0], [0, 0.7]]);
  ho("all clicks in one point", bed, [[0.2, 0.1], [0.2, 0.1], [0.2, 0.1], [0.2, 0.1]]);
  ho("nearly straight corner", bed, [[-1, 0.5], [0, 0.51], [1, 0.5], [0, -0.6]]);
  ho("tiny quad", bed, [[0, 0], [0.0005, 0], [0.0005, 0.0005], [0, 0.0005]]);
  ho("big bed, odd numbers", [[123.4, 77.7], [1650.2, 81.3], [1648.9, 1020.6], [119.8, 1018.1]], [[-1.32, 0.91], [1.27, 0.88], [1.3, -0.95], [-1.35, -0.92]]);
  ho("too few points", bed.slice(0, 3), [[0, 0], [1, 0], [1, 1]]);
  // limit cases (found with a fault check on cameramath.rs)
  ho("clicks almost on a line (pivot 1e-14)", bed, [[0, 0], [1, 1e-14], [2, 2.00000000000001e-14], [3, 3e-14]]);
  ho("clicks 1e-15 apart", bed, [[0, 0], [1e-15, 0], [1e-15, 1e-15], [0, 1e-15]]);
  ho("huge numbers overflow", [[1e200, 1e200], [3e200, 1e200], [3e200, 2e200], [1e200, 2e200]], [[-1e200, 1e200], [1e200, 1e200], [1e200, -1e200], [-1e200, -1e200]]);

  const mk = (name: string, bedW: number, bedH: number, power: number, speed: number, size: number, sMax: number, dynamic: boolean) => {
    // the G-code of the marks is written only in Rust now; the pinned answer was recorded when TypeScript wrote it too
    const points = markPositions(bedW, bedH) as P2[], job = { op: "marks", bedW, bedH, points, power, speed, size, sMax, dynamic };
    add("marks: " + name, job, rustNow("camera_check", { job }));
  };
  mk("400 x 300, M4", 400, 300, 8, 1500, 10, 1000, true);
  mk("odd bed, M3", 433.3, 287.5, 12.5, 1234.5, 7.3, 255, false);
  mk("power under 1 %", 300, 300, 0.2, 800, 5, 1000, true);
  mk("power over 100 %", 300, 300, 250, 800, 5, 1000, true);
  mk("tiny S max", 500, 500, 3, 3000, 12, 10, false);
  mk("halves on the bed", 101, 99, 50, 999.5, 0.0005, 1000, true);
  mk("cross size with a third decimal", 400, 300, 8, 1500, 7.345, 1000, true);

  const le = (name: string, ar: number, k1: number) => {
    const pts: P2[] = [[0.5, 0.5], [0, 0], [1, 1], [0.25, 0.8], [0.93, 0.07], [0.6, 0.41]];
    add("lens: " + name, { op: "lens", pts, ar, k1 }, lensSummary(pts, ar, k1));
  };
  le("no distortion", 16 / 9, 0);
  le("barrel", 16 / 9, -0.18);
  le("pincushion", 4 / 3, 0.12);
  le("strong barrel", 16 / 9, -0.6);

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
