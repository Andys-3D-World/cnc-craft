// Puzzle: TypeScript (src/puzzle.ts) and Rust (src-tauri/src/puzzle.rs) must give the same outline and cut lines – every
// outline, grids from 1 × 1 to many pieces, small and big knobs, no and full irregularity, several seeds.
// Pinned in fixtures/puzzle-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test puzzles
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { PUZZLE_SHAPES, type PuzzleOptions } from "../src/puzzle.ts";
import { puzzle, near } from "./rustGen.ts";

const file = new URL("./fixtures/puzzle-cases.json.gz", import.meta.url);
const base: PuzzleOptions = { w: 200, h: 150, cols: 4, rows: 3, shape: "rect", tab: 100, jitter: 50, seed: 7 };

test("puzzle: pinned result for Rust (puzzle-cases.json.gz)", () => {
  const cases: { name: string; o: PuzzleOptions; want: unknown }[] = [];
  const add = (name: string, more: Partial<PuzzleOptions>) => { const o = { ...base, ...more }; cases.push({ name, o, want: JSON.parse(JSON.stringify(puzzle(o))) }); };
  for (const shape of PUZZLE_SHAPES) for (const seed of [7, 42]) add(`${shape} ${seed}`, { shape, seed });
  add("one piece", { cols: 1, rows: 1 });
  add("one row", { cols: 6, rows: 1, shape: "rounded" });
  add("many", { cols: 12, rows: 9, w: 300, h: 220, shape: "oval" });
  add("small knobs", { tab: 60, jitter: 0 });
  add("big knobs", { tab: 140, jitter: 100, shape: "heart" });
  add("odd size", { w: 137.5, h: 91.3, cols: 5, rows: 4, seed: 3 });
  add("narrow cells", { w: 300, h: 40, cols: 10, rows: 2 });
  add("seed 0", { seed: 0 });
  assert.ok(cases.length >= 15);
  const out = JSON.stringify(cases) + "\n";
  // only Rust makes them now: its answers come in its own field order – the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
