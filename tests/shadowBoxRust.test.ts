// Shadow boxes: TypeScript (src/shadowBox.ts) and Rust (src-tauri/src/shadowbox.rs) must give the same box – layers with
// landscape, close holes filled, base plate with sky (moon, sun, motifs per theme), bow, cable hole, text in front on
// bars or engraved at the back, stand with slots. Round outlines are compared by parts, rings and area (see compare in
// shadowbox.rs), tabs, slots and sizes exactly. Pinned in fixtures/shadowbox-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test shadow_boxes
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { BOX_SHAPES, type ShadowBoxOptions } from "../src/shadowBox.ts";
import { shadowBox, near } from "./rustGen.ts";
import type { OrnamentText } from "../src/ornament.ts";
import type { XY } from "../src/nameConnect.ts";

const file = new URL("./fixtures/shadowbox-cases.json.gz", import.meta.url);
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
const ring = (cx: number, cy: number, r: number, n = 20, rx = r): XY[] => { const p = Array.from({ length: n }, (_, i) => [cx + rx * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)] as XY); return [...p, p[0]]; };
const word: OrnamentText = { area: [[ring(4, 5, 5, 24, 4), ring(4, 5, 3, 24, 2).reverse()], [rect(9.5, 0, 11, 12)], [rect(12.5, 0, 14, 7)], [ring(13.25, 9, 0.9, 12)]], lines: [] };
const twoLines: OrnamentText = { area: [...word.area, ...word.area.map(p => p.map(r => r.map(([x, y]) => [x + 2, y - 16] as XY)))], lines: [] };
const single: OrnamentText = { area: [], lines: [{ pts: [[0, 0], [3, 10], [6, 0]], closed: false }] };
const base: ShadowBoxOptions = { shape: "arch", h: 150, layers: 3, frame: 8, scene: "village", seed: 3, sky: "engrave", bow: false, stand: true, t: 3, gap: 5, cable: true };

test("shadow box: pinned result for Rust (shadowbox-cases.json.gz)", () => {
  const cases: { name: string; job: { o: ShadowBoxOptions; text: OrnamentText }; want: unknown }[] = [];
  const add = (name: string, more: Partial<ShadowBoxOptions>, text: OrnamentText = { area: [], lines: [] }) => {
    const o = { ...base, ...more };
    let want: unknown;
    want = JSON.parse(JSON.stringify(shadowBox(o, text)));
    cases.push({ name, job: { o, text }, want });
  };
  for (const shape of BOX_SHAPES) add(`shape ${shape}`, { shape, layers: 2 });
  for (const theme of ["christmas", "easter", "halloween", "summer", "autumn", "love"] as const) add(`theme ${theme}`, { theme, scene: "trees", seed: 5 });
  add("sky cut", { sky: "cut", bow: true });
  add("no sky no stand", { sky: "none", stand: false, cable: false });
  add("text front", { textPos: "front" }, word);
  add("text front two lines", { textPos: "front", textLines: 2, h: 200 }, twoLines);
  add("text back", { textPos: "back", sky: "cut" }, word);
  add("text single line", { textPos: "back" }, single);
  add("five layers", { layers: 5, scene: "hills", gap: 0 });
  add("one layer", { layers: 1, scene: "gifts" });
  add("small heart", { shape: "heart", h: 60, frame: 3, t: 1 });
  add("seed 0", { seed: 0 });
  assert.ok(cases.length >= 20);
  const out = JSON.stringify(cases) + "\n";
  // only Rust makes them now: its answers come in its own field order – the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
