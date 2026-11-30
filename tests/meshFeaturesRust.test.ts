// STL feature recognition: TypeScript (src/meshFeatures.ts) and Rust (src-tauri/src/stlslice.rs, recognize_features)
// must find the same outlines, holes and pockets. This test builds models, pins what the TypeScript finds in
// tests/fixtures/meshfeatures-cases.json.gz; `cargo test same_mesh_features` runs the same triangles in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/meshFeaturesRust.test.ts
import "./rustGen.ts"; // loads the WebAssembly (STL slices are cut only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { meshFromPositions, viewCoords, weldMesh, type StlView } from "../src/stlMesh.ts";
import { recognizeFeatures } from "../src/meshFeatures.ts";

const file = new URL("./fixtures/meshfeatures-cases.json.gz", import.meta.url);
type V = [number, number, number];
type Tri = [V, V, V];

const box = (x0: number, y0: number, z0: number, x1: number, y1: number, z1: number): Tri[] => {
  const v: V[] = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
  const f = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
  return f.map(t => [v[t[0]], v[t[1]], v[t[2]]] as Tri);
};
/** prism over a polygon from z0 to z1; inward = the faces point inside (a hole or a pocket in a body) */
const prism = (poly: [number, number][], z0: number, z1: number, inward = false): Tri[] => {
  const out: Tri[] = [];
  const n = poly.length, c = poly.reduce((s, p) => [s[0] + p[0] / n, s[1] + p[1] / n], [0, 0]);
  for (let i = 0; i < n; i++) {
    const a = poly[i], b = poly[(i + 1) % n];
    const q: Tri[] = [[[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1]], [[a[0], a[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]],
      [[c[0], c[1], z0], [b[0], b[1], z0], [a[0], a[1], z0]], [[c[0], c[1], z1], [a[0], a[1], z1], [b[0], b[1], z1]]];
    for (const t of q) out.push(inward ? [t[0], t[2], t[1]] : t);
  }
  return out;
};
const circle = (cx: number, cy: number, r: number, n: number): [number, number][] => Array.from({ length: n }, (_, i) => [cx + r * Math.cos((2 * Math.PI * i) / n), cy + r * Math.sin((2 * Math.PI * i) / n)]);
const square = (x0: number, y0: number, s: number): [number, number][] => [[x0, y0], [x0 + s, y0], [x0 + s, y0 + s], [x0, y0 + s]];

test("STL features: pinned result for Rust (meshfeatures-cases.json.gz)", () => {
  const cases: { name: string; job: { source: string; view: StlView; height: number }; positions: number[]; want: unknown }[] = [];
  const add = (name: string, tris: Tri[], view: StlView = "top") => {
    const pos = new Float32Array(tris.length * 9);
    tris.forEach((t, i) => t.forEach((v, k) => v.forEach((x, j) => (pos[i * 9 + k * 3 + j] = x))));
    const welded = weldMesh(meshFromPositions(pos));
    const res = recognizeFeatures(welded, viewCoords(welded, view));
    cases.push({ name, job: { source: "positions", view, height: 0 }, positions: [...pos], want: JSON.parse(JSON.stringify(res)) });
  };
  add("plain plate", box(0, 0, 0, 60, 40, 6));
  add("plate with a through hole", [...box(0, 0, 0, 60, 40, 6), ...prism(circle(20, 20, 6, 24), 0, 6, true)]);
  add("plate with a pocket", [...box(0, 0, 0, 60, 40, 10), ...prism(square(30, 10, 15), 4, 10, true)]);
  add("hole, pocket and a deeper pocket", [...box(0, 0, 0, 80, 50, 12), ...prism(circle(15, 25, 5, 20), 0, 12, true), ...prism(square(35, 10, 12), 6, 12, true), ...prism(square(55, 20, 10), 2, 12, true)]);
  add("hole only from below", [...box(0, 0, 0, 60, 40, 8), ...prism(circle(30, 20, 5, 16), 0, 4, true)]);
  add("stepped outline", [...box(0, 0, 0, 60, 40, 5), ...box(10, 10, 5, 50, 30, 9)]);
  add("viewed from the front", [...box(0, 0, 0, 60, 40, 6), ...prism(circle(20, 20, 6, 24), 0, 6, true)], "front");
  add("flat triangle only", [[[0, 0, 0], [10, 0, 0], [0, 10, 0]]]);

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
