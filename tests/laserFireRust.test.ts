// Laser test fire: the S value and the commands for firing at standstill now come from Rust (src-wasm/laserfire.rs,
// command laser_fire). They must be exactly what the former TypeScript calculation gave (pinned in fixtures/laserfire-pinned.json.gz), for every percent the field
// can hold (also below 0, above 100, fractions and huge values) and every maximum S ($30 of 1, 255, 1000, 24000 …),
// with and without GRBL. Firing itself (only while the button is held, with a time limit) stays in the window.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { laserFire, type LaserFire } from "../src/laserFire.ts";
import { pinned } from "./pinned.ts";

let seed = 9;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;

test("laser test fire values from Rust equal the window's", () => {
  const ps = [0, 0.05, 0.1, 0.33, 0.5, 1, 1.5, 2.25, 5, 12.345, 33.3, 50, 99.99, 100, 100.0001, 150, -1, -0.04, 1e-9, 1e21, 7.45, 0.15];
  const ms = [1, 10, 100, 255, 1000, 1024, 10000, 12000, 24000, 0.5, 333.3, 1e20];
  for (let k = 0; k < 3000; k++) { ps.push(Math.round(rnd() * 100000) / 1000); ms.push(rnd() < 0.5 ? Math.round(rnd() * 30000) : rnd() * 5000); }
  const cases: [number, number, boolean][] = [];
  for (let i = 0; i < ps.length; i++) for (const sMax of [ms[i % ms.length], ms[(i * 7) % ms.length], 1000]) for (const grbl of [true, false]) cases.push([ps[i], sMax, grbl]);
  const wants = pinned<LaserFire[]>("laserfire");
  let n = 0;
  for (const [i, [p, sMax, grbl]] of cases.entries()) {
    const want = wants[i];
    const r = rustNow<LaserFire>("laser_fire", { percent: p, sMax, grbl });
    assert.ok(r, "Rust answers");
    assert.deepEqual(r, want, JSON.stringify({ p, sMax, grbl }));
    assert.deepEqual(laserFire(p, sMax, grbl), want);
    n++;
  }
  assert.ok(n > 18000);
  assert.deepEqual(laserFire(1, 1000, true), { s: 10, lines: ["G1 F100", "M3 S10"] });
});
