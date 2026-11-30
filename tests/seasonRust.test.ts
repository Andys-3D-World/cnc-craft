// Season shapes and landscapes: TypeScript (src/seasonShapes.ts, src/landscape.ts) and Rust
// (src-tauri/src/seasonshapes.rs, src-tauri/src/landscape.rs) must give the same shapes – every outline, motif, topper
// and landscape item, the random numbers from a seed, and whole landscapes of every kind with several seeds, widths and
// house shares. Pinned in fixtures/season-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test landscape
import "./rustGen.ts"; // loads the WebAssembly (area building blocks are only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { seasonOutline, seasonMotif, seasonTopper, SEASON_SHAPES, SEASON_MOTIFS, SEASON_TOPPERS,
  tulip, flowerItem, eggItem, roundTree, mushroomItem, palm, tombstone, bareTree, jackLantern } from "../src/seasonShapes.ts";
import { scene, rng, SCENE_KINDS, type SceneOptions } from "../src/landscape.ts";

const file = new URL("./fixtures/season-cases.json.gz", import.meta.url);

test("season shapes and landscapes: pinned result for Rust (season-cases.json.gz)", () => {
  const cases: { name: string; fn: string; args: Record<string, unknown>; want: unknown }[] = [];
  const add = (name: string, fn: string, args: Record<string, unknown>, run: () => unknown) => {
    let want: unknown;
    try { want = JSON.parse(JSON.stringify(run())); } catch (e) { want = { err: e instanceof TypeError ? "TypeError" : String((e as Error).message) }; }
    cases.push({ name, fn, args, want });
  };
  for (const kind of SEASON_SHAPES) add(`outline ${kind}`, "outline", { kind }, () => seasonOutline(kind));
  for (const kind of SEASON_MOTIFS) add(`motif ${kind}`, "motif", { kind }, () => seasonMotif(kind));
  for (const kind of SEASON_TOPPERS) for (const [top, S] of [[0.5, 1], [42, 60]]) add(`topper ${kind} ${S}`, "topper", { kind, top, S }, () => seasonTopper(kind, top, S));
  const items = { tulip, flower: flowerItem, egg: eggItem, roundTree, mushroom: mushroomItem, palm, tombstone, bareTree, jack: jackLantern };
  for (const [kind, f] of Object.entries(items)) for (const [x, y, h] of [[0, 0, 1], [12.5, -3, 17]]) add(`item ${kind} ${h}`, "item", { kind, x, y, h }, () => f(x, y, h));
  for (const seed of [0, 1, 3, 7.9, -5, 4294967297, 123456789]) add(`rng ${seed}`, "rng", { seed }, () => { const r = rng(seed); return Array.from({ length: 5 }, () => r()); });
  const base: SceneOptions = { x0: -40, x1: 40, bottom: -30, base: -15, hill: 4, item: 14, kind: "village", seed: 3 };
  for (const kind of SCENE_KINDS) for (const seed of [3, 11]) add(`scene ${kind} ${seed}`, "scene", { o: { ...base, kind, seed } }, () => scene({ ...base, kind, seed }));
  add("scene wide village many houses", "scene", { o: { ...base, x0: -90, x1: 90, houses: 0.9, seed: 5 } }, () => scene({ ...base, x0: -90, x1: 90, houses: 0.9, seed: 5 }));
  for (const seed of [21, 22, 23, 24, 25, 26]) add(`scene wide village ${seed}`, "scene", { o: { ...base, x0: -120, x1: 120, houses: 0.8, seed } }, () => scene({ ...base, x0: -120, x1: 120, houses: 0.8, seed }));
  add("scene village no houses", "scene", { o: { ...base, houses: 0, seed: 8 } }, () => scene({ ...base, houses: 0, seed: 8 }));
  add("scene small items", "scene", { o: { ...base, kind: "gifts", item: 6, seed: 2 } }, () => scene({ ...base, kind: "gifts", item: 6, seed: 2 }));
  add("scene big hills", "scene", { o: { ...base, kind: "easter", hill: 12, item: 20, seed: 4 } }, () => scene({ ...base, kind: "easter", hill: 12, item: 20, seed: 4 }));
  add("scene no width", "scene", { o: { ...base, x1: -40 } }, () => scene({ ...base, x1: -40 }));
  assert.ok(cases.length >= 60);
  const text = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(text, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), text, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
