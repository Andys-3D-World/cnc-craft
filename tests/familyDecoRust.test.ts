// Family decorations: TypeScript (src/familyDeco.ts) and Rust (src-tauri/src/familydeco.rs) must give the same
// decorations – a bar or branch with the family name and a tag per person on a thread, bar and motifs as one part, or one
// big tree with all names (short names at the top) – for every motif, engraved or scored letters, single-line fonts,
// many names, and every error (no names, too small, hole too small). Point for point where sine and cosine allow, else
// by parts, rings, areas and lines (see compare in familydeco.rs).
// Pinned in fixtures/familydeco-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test family_decorations
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { FAMILY_MOTIFS, FAMILY_LAYOUTS, type FamilyOptions } from "../src/familyDeco.ts";
import type { OrnamentText } from "../src/ornament.ts";
import type { XY } from "../src/nameConnect.ts";
import { familyDeco, near, rust } from "./rustGen.ts";

const file = new URL("./fixtures/familydeco-cases.json.gz", import.meta.url);
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
const ring = (cx: number, cy: number, r: number, n = 16, rx = r): XY[] => { const p = Array.from({ length: n }, (_, i) => [cx + rx * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)] as XY); return [...p, p[0]]; };
// letters at x: A with its hole, O, l, i with a dot – put together into names of different widths
const A = (x: number) => [[[x, 0], [x + 3, 0], [x + 4, 3], [x + 8, 3], [x + 9, 0], [x + 12, 0], [x + 7.5, 16], [x + 4.5, 16], [x, 0]], [[x + 5, 6], [x + 7, 6], [x + 6, 11], [x + 5, 6]]] as XY[][];
const O = (x: number) => [ring(x + 5, 8, 8, 16, 5), ring(x + 5, 8, 5, 12, 2.5).reverse()];
const l = (x: number) => [rect(x, 0, x + 2.5, 16)];
const i = (x: number) => [[rect(x, 0, x + 2.5, 11)], [ring(x + 1.25, 14, 1.4, 10)]];
const name = (spec: string): OrnamentText => {
  const area: XY[][][] = [];
  let x = 0;
  for (const ch of spec) {
    if (ch === "A") { area.push(A(x)); x += 13; } else if (ch === "O") { area.push(O(x)); x += 11.5; } else if (ch === "l") { area.push(l(x)); x += 4; } else { area.push(...i(x)); x += 4; }
  }
  return { area, lines: [] };
};
const single: OrnamentText = { area: [], lines: [{ pts: [[0, 10], [8, 10], [0, 0], [8, 0]], closed: false }, { pts: [[11, 0], [11, 10]], closed: false }] };
const none: OrnamentText = { area: [], lines: [] };
const family = name("AlOAl");
const names = [name("AiA"), name("OlO"), name("Ai"), name("AlOiA")];
const base: FamilyOptions = { layout: "branch", motif: "ball", bar: "plain", size: 50, holeD: 4, inner: "engrave" };

test("family decorations: pinned result for Rust (familydeco-cases.json.gz)", () => {
  const cases: { name: string; job: { o: FamilyOptions; family: OrnamentText; names: OrnamentText[] }; want: unknown }[] = [];
  const add = (nm: string, more: Partial<FamilyOptions>, fam = family, list = names) => {
    const o = { ...base, ...more };
    let want: unknown;
    want = JSON.parse(JSON.stringify(familyDeco(o, fam, list)));
    cases.push({ name: nm, job: JSON.parse(JSON.stringify({ o, family: fam, names: list })), want });
  };
  for (const motif of FAMILY_MOTIFS) add(`branch ${motif}`, { motif });
  for (const layout of FAMILY_LAYOUTS) add(`${layout} branch bar scored`, { layout, bar: "branch", inner: "score", size: layout === "tree" ? 150 : 45 });
  for (const motif of ["heart", "hat", "snowman", "star"] as const) add(`joined ${motif}`, { layout: "joined", motif });
  add("joined big", { layout: "joined", motif: "egg", size: 90, bar: "branch" });
  for (const size of [60, 100, 200]) add(`tree ${size}`, { layout: "tree", size });
  add("tree too small", { layout: "tree", size: 50 });
  add("tree many names", { layout: "tree", size: 220 }, family, [...names, ...names, name("i"), name("AA")]);
  add("tree tiny for its names", { layout: "tree", size: 60 }, family, [...names, ...names, ...names]);
  add("single-line font", {}, single, [single, name("Ai")]);
  add("tree single-line", { layout: "tree", size: 120 }, single, [single, single]);
  add("one name", { motif: "bell" }, family, [name("AlA")]);
  add("one single line", {}, { area: [], lines: [{ pts: [[0, 0], [9, 10]], closed: false }] }, [{ area: [], lines: [{ pts: [[0, 10], [6, 0], [12, 10]], closed: false }] }]);
  add("one name small", { motif: "heart", size: 20, holeD: 2 }, family, [name("i")]);
  add("just big enough", { size: 22 });
  add("tree just under 60", { layout: "tree", size: 59 }, family, [name("Ai")]);
  for (const n of [5, 6, 7, 8, 10, 11, 12]) add(`tree 80 with ${n} names`, { layout: "tree", size: 80 }, family, Array.from({ length: n }, (_, k) => name(["Ai", "lOl", "AiA", "O"][k % 4])));
  add("thirteen names", { motif: "star", size: 30 }, family, Array.from({ length: 13 }, (_, k) => name(k % 2 ? "Ai" : "lOl")));
  add("empty names skipped", {}, family, [none, name("Ai"), none]);
  add("no names", {}, family, [none, none]);
  add("no family name", { motif: "tree" }, none, names);
  add("too small", { size: 15 });
  add("too big", { size: 2500 });
  add("no hole", { holeD: 0 });
  add("big hole", { holeD: 12, size: 40 });
  add("odd numbers", { motif: "flower", size: 47.3, holeD: 3.3, bar: "branch" });
  assert.ok(cases.length >= 35 && cases.filter(c => !(c.want as { error?: string }).error).length >= 25);
  const out = JSON.stringify(cases) + "\n";
  // only Rust makes them now: its answers come in its own field order – the content is compared (numbers to 1e-9);
  // the cases in LOOSE (as in the Rust file) only by Rust's own looser comparison, like `cargo test`
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  const LOOSE = new Set<string>();
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as typeof cases;
  assert.equal(cases.length, pinned.length);
  cases.forEach((c, i) => {
    if (!LOOSE.has(c.name)) { near(c.want, pinned[i].want, c.name); return; }
    assert.deepEqual(rust<{ diff: unknown }>("family_deco_check", { job: c.job, want: pinned[i].want }), { diff: null }, c.name);
  });
});
