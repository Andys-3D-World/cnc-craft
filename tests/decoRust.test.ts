// Decoration milling: TypeScript (src/deco/texture.ts, src/deco/ridge.ts) and Rust (src-tauri/src/deco.rs) must give the
// same textures – lines, cross, diamond, waves, zigzag, brick, hex, scales, basket, rays, rings, dots and hammer, at several
// angles and spacings, with inset, in areas with holes, too fine – and the same raised-letter plan: nesting of the
// contours, the widest inner distance, the depth plan (cone limit, flat top) and the heights at the edge.
// Pinned in fixtures/deco-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test same_deco
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { makeTexture, TEXTURE_KINDS, type Pt, type TextureOpts } from "../src/deco/texture.ts";
import { nesting, inradius, ridgeDepth, ridgeHeight, type RidgeOpts } from "../src/deco/ridge.ts";

const file = new URL("./fixtures/deco-cases.json.gz", import.meta.url);
const rect = (x0: number, y0: number, x1: number, y1: number): Pt[] => [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x1, y: y1 }, { x: x0, y: y1 }];
const ring = (cx: number, cy: number, r: number, n = 48, rx = r): Pt[] => Array.from({ length: n }, (_, i) => ({ x: cx + rx * Math.cos(2 * Math.PI * i / n), y: cy + r * Math.sin(2 * Math.PI * i / n) }));
const letterL: Pt[][] = [[{ x: 0, y: 0 }, { x: 30, y: 0 }, { x: 30, y: 8 }, { x: 9, y: 8 }, { x: 9, y: 40 }, { x: 0, y: 40 }]];
const letterO: Pt[][] = [ring(15, 20, 20, 48, 15), ring(15, 20, 12, 36, 7)];
const letterB: Pt[][] = [rect(0, 0, 24, 40), rect(6, 6, 16, 17), rect(6, 23, 16, 34)];

test("decoration milling: pinned result for Rust (deco-cases.json.gz)", () => {
  const textures: { name: string; loops: Pt[][]; o: TextureOpts; want: unknown }[] = [];
  const add = (name: string, loops: Pt[][], o: Partial<TextureOpts>) => {
    const opts: TextureOpts = { kind: "lines", spacing: 3, angle: 0, inset: 0.5, seed: 1, ...o };
    let want: unknown;
    try { want = JSON.parse(JSON.stringify(makeTexture(loops, opts))); } catch (e) { want = { err: String((e as Error).message) }; }
    textures.push({ name, loops, o: opts, want });
  };
  const plate = [rect(0, 0, 60, 40)], ringed = [ring(0, 0, 30), ring(0, 0, 12)];
  for (const kind of TEXTURE_KINDS) add(`${kind} plate`, plate, { kind });
  for (const kind of TEXTURE_KINDS) add(`${kind} ring at 30°`, ringed, { kind, angle: 30, spacing: 2.5 });
  add("lines at 45° no inset", plate, { angle: 45, inset: 0 });
  add("waves big inset", letterO, { kind: "waves", inset: 2 });
  add("hammer other seed", plate, { kind: "hammer", seed: 4711 });
  add("hammer seed 0", plate, { kind: "hammer", seed: 0 });
  add("dots letter B", letterB, { kind: "dots", spacing: 1.5 });
  add("rings letter L", letterL, { kind: "rings", spacing: 1.2 });
  add("too fine", plate, { spacing: 0.01 });
  add("dots too many", [rect(0, 0, 400, 400)], { kind: "dots", spacing: 0.3 });
  add("inset eats all", [rect(0, 0, 4, 4)], { inset: 3 });
  add("no loops", [], {});
  add("odd numbers", letterO, { kind: "basket", spacing: 1.7, angle: -17.5, inset: 0.37 });
  const ridges: { name: string; loops: Pt[][]; o: RidgeOpts; want: unknown; heights: number[] }[] = [];
  const addR = (name: string, loops: Pt[][], o: Partial<RidgeOpts>) => {
    const opts: RidgeOpts = { angle: 60, tipDia: 0.2, toolDia: 6, maxDepth: 3, ...o };
    const inr = inradius(loops), plan = ridgeDepth(inr, opts);
    ridges.push({ name, loops, o: opts, want: JSON.parse(JSON.stringify({ nest: nesting(loops), inr, plan })), heights: Array.from({ length: 11 }, (_, k) => ridgeHeight(k * 0.7, plan.depth, opts)) });
  };
  addR("letter L", letterL, {});
  addR("letter O", letterO, {});
  addR("letter B", letterB, { angle: 90 });
  addR("thin stroke deep", [rect(0, 0, 2, 30)], { maxDepth: 10 });
  addR("short cone", [rect(0, 0, 30, 30)], { toolDia: 1, maxDepth: 10 });
  addR("flat top", [rect(0, 0, 30, 30)], { maxDepth: 1 });
  addR("wide tip", letterO, { tipDia: 3, angle: 30 });
  addR("tall narrow", [rect(0, 0, 3, 120)], {});
  addR("two letters", [...letterL, ...letterO.map(l => l.map(q => ({ x: q.x + 40, y: q.y })))], { angle: 120 });
  addR("no loops", [], {});
  const out = JSON.stringify({ textures, ridges }) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
