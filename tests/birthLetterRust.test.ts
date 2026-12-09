// Birth letters: TypeScript (src/birthLetter.ts) and Rust (src-tauri/src/birthletter.rs) must give the same layout –
// the name in the widest band, the date below it (centred, moved aside or smaller), the divider, own pictures as big as
// they fit, the birth facts where there is most room, small motifs filling the rest, and the warnings – and the same
// symbols, motifs, dividers and fitted lines. Letters A, O, L, H, a round letter and a letter in two parts.
// Pinned in fixtures/birthletter-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test birth_letters
import { test } from "node:test";
import { layoutBirth, near } from "./rustGen.ts";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { MultiPolygon } from "polygon-clipping";
import { MOTIF_KINDS, type LayoutInput, type XY } from "../src/birthLetter.ts";
import { iconLines, dividerLines, fitLines, ICON_KINDS } from "./camParts.ts";

const file = new URL("./fixtures/birthletter-cases.json.gz", import.meta.url);
const ring = (cx: number, cy: number, r: number, n = 48, rx = r): XY[] => { const p = Array.from({ length: n }, (_, i) => [cx + rx * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)] as XY); return [...p, p[0]]; };
const scale = (m: MultiPolygon, k: number): MultiPolygon => m.map(p => p.map(r => r.map(([x, y]) => [x * k, y * k] as XY)));
// letters with height 1
const A: MultiPolygon = [[[[0, 0], [0.22, 0], [0.3, 0.22], [0.6, 0.22], [0.68, 0], [0.9, 0], [0.56, 1], [0.34, 1], [0, 0]], [[0.36, 0.38], [0.54, 0.38], [0.45, 0.68], [0.36, 0.38]]]];
const O: MultiPolygon = [[ring(0.42, 0.5, 0.5, 64, 0.42), ring(0.42, 0.5, 0.3, 48, 0.24).reverse()]];
const L: MultiPolygon = [[[[0, 0], [0.7, 0], [0.7, 0.22], [0.24, 0.22], [0.24, 1], [0, 1], [0, 0]]]];
const H: MultiPolygon = [[[[0, 0], [0.24, 0], [0.24, 0.4], [0.56, 0.4], [0.56, 0], [0.8, 0], [0.8, 1], [0.56, 1], [0.56, 0.6], [0.24, 0.6], [0.24, 1], [0, 1], [0, 0]]]];
const round: MultiPolygon = [[ring(0.5, 0.5, 0.5, 72)]];
const two: MultiPolygon = [[[[0, 0], [0.5, 0], [0.5, 0.7], [0, 0.7], [0, 0]]], [ring(0.25, 0.86, 0.13, 24)]];

test("birth letters: pinned result for Rust (birthletter-cases.json.gz)", () => {
  const icons = [...ICON_KINDS, ...MOTIF_KINDS, "unknown"].map(kind => ({ kind, want: JSON.parse(JSON.stringify(iconLines(kind as never))) }));
  const dividers = [[40, 6], [12.5, 3.3], [100, 10], [5, 8]].map(([w, h]) => ({ w, h, want: JSON.parse(JSON.stringify(dividerLines(w, h))) }));
  const fits = [["clock", { x: 10, y: 20, w: 30, h: 15 }], ["leaf", { x: -5, y: 3, w: 8, h: 12 }], ["butterfly", { x: 0, y: 0, w: 1, h: 1 }]].map(([kind, b]) =>
    ({ kind, b, want: JSON.parse(JSON.stringify(fitLines(iconLines(kind as never), b as never))) }));

  const layouts: { name: string; inp: LayoutInput; want: unknown }[] = [];
  const base: Omit<LayoutInput, "letter"> = { height: 200, margin: 4, nameRatio: 4, nameSize: 22, dateRatio: 6, dateSize: 6, infos: [{ w: 24, h: 26 }, { w: 30, h: 26 }, { w: 14, h: 14 }],
    images: [0.75], imageMax: 42, motifs: 6, motifSize: 9 };
  const add = (name: string, letter: MultiPolygon, more: Partial<LayoutInput> = {}) => {
    const inp: LayoutInput = { ...base, letter: scale(letter, (more.height ?? base.height)), ...more };
    layouts.push({ name, inp: JSON.parse(JSON.stringify(inp)), want: JSON.parse(JSON.stringify(layoutBirth(inp))) });
  };
  for (const [nm, m] of [["A", A], ["O", O], ["L", L], ["H", H], ["round", round], ["two parts", two]] as const) add(`letter ${nm}`, m);
  add("A no name", A, { nameRatio: 0 });
  add("A no date", A, { dateRatio: 0 });
  add("A long name", A, { nameRatio: 12 });
  add("A big name", A, { nameSize: 40 });
  add("O wide date", O, { dateRatio: 14 });
  add("L date beside", L, { dateRatio: 4, dateSize: 9 });
  add("H pictures", H, { images: [0.75, 1.5, 1, 0.5] });
  add("round many motifs", round, { motifs: 40, motifSize: 7 });
  add("A no infos", A, { infos: [], images: [] });
  add("A big infos", A, { infos: [{ w: 70, h: 60 }, { w: 60, h: 60 }] });
  add("A small letter", A, { height: 60, margin: 2, motifSize: 4 });
  add("A tiny letter", A, { height: 25, margin: 1 });
  add("O large", O, { height: 400, margin: 6, motifs: 10, motifSize: 14 });
  add("H wide margin", H, { margin: 15 });
  add("L no motifs", L, { motifs: 0 });
  add("two parts tall picture", two, { images: [3] });
  add("A odd numbers", A, { height: 173.3, margin: 3.7, nameRatio: 5.31, nameSize: 19.5, dateRatio: 7.7, dateSize: 5.5, motifs: 3.5, motifSize: 8.3, imageMax: 33 });
  for (const dateRatio of [7, 8, 9, 10, 11]) add(`A date ratio ${dateRatio}`, A, { dateRatio, dateSize: 7 });
  for (const dateRatio of [7, 9]) add(`O date ratio ${dateRatio}`, O, { dateRatio, dateSize: 8 });
  for (const s of [40, 45, 50, 55]) add(`A one big info ${s}`, A, { infos: [{ w: s, h: s * 0.9 }], images: [] });
  add("round date only at 70 %", round, { dateRatio: 11.5, dateSize: 10 });
  add("A big info only at 60 %", A, { infos: [{ w: 62.5, h: 56.25 }], images: [], motifs: 0 });
  add("empty letter", [], {});
  assert.ok(layouts.length >= 20);
  const out = JSON.stringify({ icons, dividers, fits, layouts }) + "\n";
  // the layout is only made by Rust now: its answers come in its own field order – the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
