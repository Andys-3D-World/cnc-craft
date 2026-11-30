// Stencil bridges: TypeScript (src/stencilBridge.ts) and Rust (src-tauri/src/stencilbridge.rs) must give the same
// result – which contours are cut-outs and which pieces would fall out, the direction of the shortest bridge, the
// strips, the new cut contours and how many pieces are still loose. Letters like O, B, A and 8, frames, rings with
// several islands, C-shaped pieces, fixed angles, up to four bridges, too narrow bridges, contours given either way round.
// Pinned in fixtures/stencil-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test stencilbridge
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { type BridgeOptions, type XY } from "../src/stencilBridge.ts";
import { bridgeIslands, near } from "./rustGen.ts";

const file = new URL("./fixtures/stencil-cases.json.gz", import.meta.url);
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const ring = (cx: number, cy: number, r: number, n = 40, rx = r): XY[] => Array.from({ length: n }, (_, i) => [cx + rx * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)] as XY);
const cShape = (cx: number, cy: number, r: number): XY[] => {
  const out: XY[] = [];
  for (let i = 0; i <= 24; i++) { const a = Math.PI / 4 + (i / 24) * Math.PI * 1.5; out.push([cx + r * Math.cos(a), cy + r * Math.sin(a)]); }
  for (let i = 24; i >= 0; i--) { const a = Math.PI / 4 + (i / 24) * Math.PI * 1.5; out.push([cx + r * 0.6 * Math.cos(a), cy + r * 0.6 * Math.sin(a)]); }
  return out;
};

test("stencil bridges: pinned result for Rust (stencil-cases.json.gz)", () => {
  const cases: { name: string; job: { loops: XY[][]; o: BridgeOptions }; want: unknown }[] = [];
  const add = (name: string, loops: XY[][], o: Partial<BridgeOptions> = {}) => {
    const opts: BridgeOptions = { width: 4, count: 1, angle: null, outerIsPart: true, ...o };
    cases.push({ name, job: { loops, o: opts }, want: JSON.parse(JSON.stringify(bridgeIslands(loops, opts))) });
  };
  const sheet = rect(0, 0, 100, 100), hole = rect(20, 20, 80, 80), mid = rect(40, 40, 60, 60);
  add("square O", [sheet, hole, mid]);
  for (const count of [1, 2, 3, 4]) add(`square O ${count} bridges`, [sheet, hole, mid], { count, width: 3 });
  for (const angle of [0, 30, 90, 200]) add(`square O at ${angle}°`, [sheet, hole, mid], { angle });
  add("square O without the sheet", [hole, mid], { outerIsPart: false });
  add("square O read as part", [hole, mid], { outerIsPart: true });
  add("bridge too thin", [sheet, hole, mid], { width: 0 });
  add("bridge wider than the piece", [sheet, hole, mid], { width: 30 });
  add("round O", [ring(50, 50, 48, 64), ring(50, 50, 30), ring(50, 50, 18)]);
  add("oval O", [rect(-60, -40, 60, 40), ring(0, 0, 30, 48, 50), ring(0, 0, 15, 48, 32)], { count: 2 });
  add("letter B", [rect(0, 0, 60, 100), rect(10, 10, 50, 90), rect(20, 20, 40, 45), rect(20, 55, 40, 80)].slice(1).concat([rect(-10, -10, 70, 110)]), { count: 2 });
  add("eight", [rect(-5, -5, 105, 205), ring(50, 50, 45), ring(50, 50, 25), ring(50, 150, 45), ring(50, 150, 25)]);
  add("frame with two islands", [rect(0, 0, 200, 100), rect(10, 10, 190, 90), rect(30, 30, 70, 70), rect(120, 30, 170, 70)], { count: 2 });
  add("two cut-outs", [rect(0, 0, 200, 100), rect(10, 10, 90, 90), rect(30, 30, 70, 70), rect(110, 10, 190, 90), ring(150, 50, 20)]);
  add("C-shaped piece", [rect(-60, -60, 60, 60), rect(-50, -50, 50, 50), cShape(0, 0, 40)]);
  add("nothing loose", [rect(0, 0, 100, 100), rect(20, 20, 80, 80)]);
  add("deep nesting", [rect(0, 0, 100, 100), rect(5, 5, 95, 95), rect(15, 15, 85, 85), rect(25, 25, 75, 75), rect(35, 35, 65, 65)], { count: 3, width: 2 });
  add("clockwise contours", [rect(0, 0, 100, 100).reverse(), rect(20, 20, 80, 80).reverse(), rect(40, 40, 60, 60)]);
  add("odd count and angle", [sheet, hole, mid], { count: 2.6, angle: 47.5, width: 2.5 });
  add("count zero", [sheet, hole, mid], { count: 0 });
  const two = [rect(0, 0, 200, 100), rect(10, 10, 190, 90), rect(30, 40, 50, 60), rect(80, 40, 100, 60), ring(150, 50, 12)];
  for (const angle of [0, 180, 90]) add(`islands in a row at ${angle}°`, two, { angle, width: 3 });
  add("islands in a row both ways", two, { angle: 0, count: 2, width: 3 });
  add("island inside an island's way", [rect(0, 0, 100, 60), rect(5, 5, 95, 55), rect(20, 25, 30, 35), rect(40, 20, 60, 40)], { angle: 0, width: 2 });
  add("tiny letter", [rect(0, 0, 10, 10), ring(5, 5, 4), ring(5, 5, 2)], { width: 0.5 });
  // a ray exactly through a corner of the piece or of the cut-out
  const diamond = (cx: number, cy: number, r: number): XY[] => [[cx - r, cy], [cx, cy - r], [cx + r, cy], [cx, cy + r]];
  add("ray through a piece corner", [sheet, hole, diamond(50, 50, 20)], { angle: 0 });
  add("ray through a cut-out corner", [sheet, diamond(50, 50, 40), mid], { angle: 0 });
  // a piece touching the edge of its cut-out
  add("piece touching the edge", [sheet, hole, rect(40, 40, 80, 60)], { angle: 0 });
  // a V-shaped piece the bridge misses (its middle lies outside it): it stays loose next to a bridged one
  const vee = (x: number, y: number): XY[] => [[x, y], [x + 20, y + 20], [x + 40, y], [x + 40, y + 6], [x + 20, y + 26], [x, y + 6]];
  add("piece the bridge misses", [rect(0, 0, 200, 100), rect(10, 10, 190, 90), rect(30, 40, 50, 60), vee(100, 30)], { angle: 270 });
  add("two pieces the bridge misses", [rect(0, 0, 260, 100), rect(10, 10, 250, 90), rect(30, 40, 50, 60), vee(80, 30), vee(160, 30)], { angle: 270, width: 2 });
  assert.ok(cases.length >= 20 && cases.some(c => (c.want as { loose: number }).loose > 0));
  assert.ok(cases.some(c => { const w = c.want as { loose: number; bridged: number }; return w.loose > 0 && w.bridged > 0; }));
  const text = JSON.stringify(cases) + "\n";
  // these answers come from Rust now (own field order): the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(text, { level: 9 })); return; }
  near(JSON.parse(text), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
