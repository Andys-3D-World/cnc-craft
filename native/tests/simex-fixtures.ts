// REFERENCE VALUES OF THE APP for the simulation page of the native trial app (native/src/simextra.rs):
// the example programs (src/sim/examples.ts) and the measuring maths (src/sim/simMeasure.ts), run in node.
//   node native/tests/simex-fixtures.ts
// writes native/tests/fixtures/simex-twins.json; `cd native && cargo test --release simextra` compares.
import { writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { EXAMPLES } from "../../src/sim/examples.ts";
import { rayAt, surfaceHit, measured, type Camera } from "../../src/sim/simMeasure.ts";

const here = dirname(fileURLToPath(import.meta.url));

const pts: [number[], number[]][] = [
  [[0, 0, 0], [10, 0, 0]], [[1.5, 2.25, -1], [-3.75, 8.125, 0.5]], [[5, 5, 0], [5, 5, -3]], [[0, 0, 0], [-7, -7, -1.25]]
];
const cams: Camera[] = [
  { yaw: -0.6, pitch: 0.95, scale: 3.2, ox: 400, oy: 300, cx: 150, cy: 150, cz: -1.5 },
  { yaw: 0, pitch: 0, scale: 2, ox: 320, oy: 240, cx: 30, cy: 20, cz: 0 },
  { yaw: 0, pitch: Math.PI / 2, scale: 2, ox: 320, oy: 240, cx: 30, cy: 20, cz: 0 },
  { yaw: 0.3, pitch: 0.4, scale: 12, ox: 200, oy: 150, cx: 4, cy: 4, cz: -1 }
];
const ray = [];
for (const cam of cams) for (const [sx, sy, z] of [[400, 300, 0], [123.5, 77.25, -2], [10, 500, 1.5]]) ray.push({ cam, sx, sy, z, r: rayAt(sx, sy, z, cam) });

// 8 × 8 Raster, 3 mm dick: in der Mitte eine Tasche 1,5 tief, darin ein durchgefrästes Loch
const h: number[] = [];
for (let j = 0; j < 8; j++) for (let i = 0; i < 8; i++) {
  const inPocket = i >= 2 && i <= 5 && j >= 2 && j <= 5, hole = i >= 3 && i <= 4 && j >= 3 && j <= 4;
  h.push(hole ? -3 : inPocket ? -1.5 : 0);
}
const grid = { nx: 8, ny: 8, x0: 0, y0: 0, cell: 1, T: 3, h: Float32Array.from(h) };
const hits = [];
for (const cam of [cams[1], cams[3], { yaw: 0, pitch: 0.001, scale: 10, ox: 40, oy: 40, cx: 4, cy: 4, cz: 0 }, { yaw: 0, pitch: 0, scale: 20, ox: 80, oy: 80, cx: 4, cy: 4, cz: 0 }, { yaw: 0.4, pitch: 0.7, scale: 20, ox: 80, oy: 80, cx: 4, cy: 4, cz: -1 }])
  for (const [sx, sy] of [[200, 150], [180, 130], [215, 160], [40, 40], [0, 0], [260, 200], [150, 120], [80, 80], [70, 95], [100, 60], [62, 62]]) hits.push({ cam, sx, sy, r: surfaceHit(sx, sy, cam, grid) });

const out = {
  examples: EXAMPLES.map(e => ({ id: e.id, lines: e.lines })),
  measure: pts.map(([a, b]) => ({ a, b, m: measured({ x: a[0], y: a[1], z: a[2], kind: "path" }, { x: b[0], y: b[1], z: b[2], kind: "path" }) })),
  ray,
  grid: { h, hits }
};
writeFileSync(resolve(here, "fixtures/simex-twins.json"), JSON.stringify(out, null, 1) + "\n");
console.log("simex-twins.json:", out.examples.length, "examples,", ray.length, "rays,", hits.length, "hits");
