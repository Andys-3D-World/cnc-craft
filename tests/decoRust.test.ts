// Decoration milling: the former TypeScript and Rust (src-tauri/src/deco.rs) must give the
// same textures – lines, cross, diamond, waves, zigzag, brick, hex, scales, basket, rays, rings, dots and hammer, at several
// angles and spacings, with inset, in areas with holes, too fine – the same raised-letter plan: nesting of the
// contours, the widest inner distance, the depth plan (cone limit, flat top) and the heights at the edge – and the same
// moulding G-code along closed and open paths for every section and cutter shape.
// Pinned in fixtures/deco-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test same_deco
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { TEXTURE_KINDS, type Pt, type TextureOpts } from "../src/deco/texture.ts";
import { makeTexture, near } from "./rustGen.ts";
interface RidgeOpts { angle: number; tipDia: number; toolDia: number; maxDepth: number }
import { MOULD_KINDS, type MouldKind } from "../src/deco/moulding.ts";
import { decoNesting as nesting, inradius, mouldLines, profileZ, ridgeDepth, ridgeHeight } from "./camParts.ts"; // only in Rust now; the fixture was recorded when TypeScript did them too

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
    want = JSON.parse(JSON.stringify(makeTexture(loops, opts)));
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
  add("tiny inset", plate, { inset: 0.0005 });
  add("lines on the edges", plate, { spacing: 4, inset: 0 });
  add("cross on the edges", plate, { kind: "cross", spacing: 4, inset: 0 });
  add("lines very fine on a big plate", [rect(0, 0, 400, 400)], { spacing: 0.08, inset: 0 });
  add("rays small plate", [rect(0, 0, 10, 10)], { kind: "rays", spacing: 3, inset: 0 });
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
  addR("very wide angle", letterO, { angle: 165 });
  addR("no loops", [], {});
  const moulds: { name: string; job: unknown; want: unknown }[] = [];
  const tools = { ball: { type: "ball", diameter: 6 }, end: { type: "endmill", diameter: 6 }, bull: { type: "bullnose", diameter: 8, cornerR: 1.5 }, taper: { type: "taper", diameter: 3.175, angle: 10, tipDia: 1 }, vbit: { type: "vbit", diameter: 12, angle: 90, tipDia: 0.2 } };
  const addM = (name: string, paths: { pts: Pt[]; closed: boolean }[], kind: MouldKind, tool: keyof typeof tools, more: Record<string, number> = {}, side: 1 | -1 = 1) => {
    const tl = tools[tool];
    const opts = { kind, width: 12, height: 6, R: tl.diameter / 2, roughOver: 2, finishOver: 0.6, stepDown: 2, allowance: 0.3, ...more };
    const r = mouldLines({ paths, side, opts, tool: tl, feed: 900, plunge: 300, safeZ: 5 });
    moulds.push({ name, job: { paths, side, opts, tool: tl, feed: 900, plunge: 300, safeZ: 5 }, want: JSON.parse(JSON.stringify(r)) });
  };
  const square = [{ pts: rect(0, 0, 80, 50), closed: true }];
  const open: { pts: Pt[]; closed: boolean }[] = [{ pts: [{ x: 0, y: 0 }, { x: 60, y: 0 }, { x: 60, y: 40 }, { x: 100, y: 40 }], closed: false }];
  for (const kind of MOULD_KINDS) addM(`${kind} square ball`, square, kind, "ball");
  for (const tool of Object.keys(tools) as (keyof typeof tools)[]) addM(`ogee square ${tool}`, square, "ogee", tool);
  addM("cove inside", square, "cove", "ball", {}, -1);
  addM("chamfer open left", open, "chamfer", "end");
  addM("round open right", open, "round", "ball", {}, -1);
  addM("bead circle", [{ pts: ring(0, 0, 30, 64), closed: true }], "bead", "ball", { width: 8, height: 3 });
  addM("groove tight corner", [{ pts: [{ x: 0, y: 0 }, { x: 40, y: 0 }, { x: 2, y: 6 }], closed: false }], "groove", "ball");
  addM("steps no allowance", square, "steps", "end", { allowance: 0, stepDown: 1.5 });
  addM("fine finish", square, "ogee", "ball", { finishOver: 0.2, roughOver: 1 });
  addM("two paths", [...square, ...open], "double", "bull");
  const profiles = MOULD_KINDS.map(kind => ({ kind, want: Array.from({ length: 41 }, (_, k) => profileZ(kind, -2 + k * 0.5, 15, 8)) }));
  const out = JSON.stringify({ textures, ridges, moulds, profiles }) + "\n";
  // these answers come from Rust now (own field order): the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
