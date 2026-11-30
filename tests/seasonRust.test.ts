// Season shapes and landscapes: Rust (src-tauri/src/seasonshapes.rs, src-tauri/src/landscape.rs) must give the pinned
// shapes – every outline, motif, topper and landscape item, the random numbers from a seed, and whole landscapes of every
// kind with several seeds, widths and house shares. Pinned in fixtures/season-cases.json.gz (made with the former
// TypeScript copy, which is gone); the same file is read by  cd src-tauri && cargo test landscape
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { SEASON_SHAPES, SEASON_MOTIFS, SEASON_TOPPERS } from "../src/seasonShapes.ts";
import { SCENE_KINDS } from "../src/landscape.ts";
import { rust, near } from "./rustGen.ts";

const file = new URL("./fixtures/season-cases.json.gz", import.meta.url);

test("season shapes and landscapes: Rust gives the pinned result (season-cases.json.gz)", () => {
  const cases: { name: string; fn: string; args: Record<string, unknown>; want: unknown }[] = JSON.parse(gunzipSync(readFileSync(file)).toString());
  assert.ok(cases.length >= 60);
  for (const c of cases) near(JSON.parse(JSON.stringify(rust("season_parts", { fn: c.fn, ...c.args }))), c.want, c.name);
  // every kind the dialogs offer is pinned
  const names = new Set(cases.map(c => c.name));
  for (const k of SEASON_SHAPES) assert.ok(names.has(`outline ${k}`), k);
  for (const k of SEASON_MOTIFS) assert.ok(names.has(`motif ${k}`), k);
  for (const k of SEASON_TOPPERS) assert.ok(names.has(`topper ${k} 60`), k);
  for (const k of SCENE_KINDS) assert.ok(names.has(`scene ${k} 3`), k);
});
