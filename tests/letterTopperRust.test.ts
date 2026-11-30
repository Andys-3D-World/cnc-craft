// Letter toppers: TypeScript (src/letterTopper.ts) and Rust (src-tauri/src/lettertopper.rs) must give the same toppers –
// every frame shape and edge (plain, scallop, beads, double), stick, hole or garland, the sign sized to reach into the
// ring, thickened, from a filled font or a single-line font, loose parts dropped. Square and hexagon frames point for
// point; round frames (oval, circle, heart) by parts, size and area (see compare in lettertopper.rs).
// Pinned in fixtures/lettertopper-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test letter_toppers
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { TOPPER_SHAPES, TOPPER_EDGES, TOPPER_MOUNTS, type TopperOptions } from "../src/letterTopper.ts";
import type { OrnamentText } from "../src/ornament.ts";
import type { XY } from "../src/nameConnect.ts";
import { near, rust } from "./rustGen.ts";

const file = new URL("./fixtures/lettertopper-cases.json.gz", import.meta.url);
const rect = (x0: number, y0: number, x1: number, y1: number): XY[] => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
const ring = (cx: number, cy: number, r: number, n = 20, rx = r): XY[] => { const p = Array.from({ length: n }, (_, i) => [cx + rx * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)] as XY); return [...p, p[0]]; };
// letters: A with its hole, 8 with two holes, i with a dot, and a single-line "Z"
const A: OrnamentText = { area: [[[[0, 0], [3, 0], [4, 3], [8, 3], [9, 0], [12, 0], [7.5, 16], [4.5, 16], [0, 0]], [[5, 6], [7, 6], [6, 11], [5, 6]]]], lines: [] };
const eight: OrnamentText = { area: [[ring(5, 12, 5, 24, 4), ring(5, 12, 2.5, 16, 2).reverse(), ring(5, 4, 4.5, 16, 3).reverse()]], lines: [] };
const eightFixed: OrnamentText = { area: [[ring(5, 4, 5, 24, 4.5), ring(5, 4, 2.5, 16, 2.4).reverse()], [ring(5, 13.5, 4.2, 24, 3.8), ring(5, 13.5, 2, 16, 1.8).reverse()]], lines: [] };
const i: OrnamentText = { area: [[rect(0, 0, 2, 10)], [ring(1, 13, 1.2, 12)]], lines: [] };
const Z: OrnamentText = { area: [], lines: [{ pts: [[0, 10], [8, 10], [0, 0], [8, 0]], closed: false }] };
const base: TopperOptions = { shape: "oval", edge: "plain", w: 70, h: 90, ring: 4, mount: "stick", stickW: 6, stickL: 60, holeD: 4, thicken: 0 };

test("letter topper: pinned result for Rust (lettertopper-cases.json.gz)", () => {
  const cases: { name: string; job: { o: TopperOptions; texts: OrnamentText[] }; want: unknown }[] = [];
  const add = (name: string, more: Partial<TopperOptions>, texts: OrnamentText[] = [A]) => {
    const o = { ...base, ...more };
    let want: unknown;
    want = JSON.parse(JSON.stringify(rust("letter_topper_check", { job: { o, texts } })));
    cases.push({ name, job: { o, texts }, want });
  };
  for (const shape of TOPPER_SHAPES) for (const edge of TOPPER_EDGES) add(`${shape} ${edge}`, { shape, edge });
  for (const mount of TOPPER_MOUNTS) add(`square mount ${mount}`, { shape: "square", mount, edge: "beads" });
  for (const mount of TOPPER_MOUNTS) add(`hexagon mount ${mount}`, { shape: "hexagon", mount });
  add("square several letters", { shape: "square" }, [A, eight, eightFixed, i, Z]);
  add("hexagon thickened", { shape: "hexagon", thicken: 0.8 }, [A, i]);
  add("square single line", { shape: "square", edge: "double" }, [Z]);
  add("oval letters", { edge: "scallop", mount: "garland" }, [A, eight, i, Z]);
  add("heart thick", { shape: "heart", thicken: 1, edge: "beads", mount: "hole" }, [eightFixed]);
  add("square narrow ring", { shape: "square", ring: 1, w: 40, h: 40 }, [A]);
  add("hexagon wide ring", { shape: "hexagon", ring: 25, h: 90 });
  add("square small beads", { shape: "square", w: 10, h: 10, edge: "beads", ring: 3 }, [i]);
  add("heart garland", { shape: "heart", mount: "garland", edge: "beads" }, [A]);
  add("square garland", { shape: "square", mount: "garland", edge: "scallop" }, [A]);
  add("hexagon no letter", { shape: "hexagon" }, [{ area: [], lines: [] }]);
  // tiny frames: only a few bumps along the edge
  add("hexagon tiny scallop", { shape: "hexagon", h: 6, edge: "scallop", mount: "hole" }, [i]);
  add("square tiny scallop", { shape: "square", w: 5, h: 5, edge: "scallop" }, [i]);
  add("square tiny beads", { shape: "square", w: 7, h: 7, edge: "beads", mount: "garland" }, [i]);
  assert.ok(cases.length >= 25);
  const out = JSON.stringify(cases) + "\n";
  // only Rust makes them now: its answers come in its own field order – the content is compared (numbers to 1e-9);
  // the cases in LOOSE (as in the Rust file) only by Rust's own looser comparison, like `cargo test`
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  const LOOSE = new Set<string>();
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as typeof cases;
  assert.equal(cases.length, pinned.length);
  cases.forEach((c, i) => {
    if (!LOOSE.has(c.name)) { near(c.want, pinned[i].want, c.name); return; }
    assert.deepEqual(rust<{ diff: unknown }>("letter_topper_check", { job: c.job, want: pinned[i].want }), { diff: null }, c.name);
  });
});
