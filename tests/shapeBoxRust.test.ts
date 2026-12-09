// Shape boxes: Rust (src-tauri/src/shapebox.rs) must give the pinned boxes (made with the former TypeScript copy) – every
// outline of the shape list, and for flex and segment walls the bottom, ring and lid plates with their slots, the flex
// strip with its living hinge, puzzle lock and tabs, the straight wall pieces, the wall info, sizes, dropped parts and
// every error (no shape, too small, too low, router with flex, tool too thick, too narrow, too tight).
// Pinned in fixtures/shapebox-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test shape_boxes
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import polygonClipping from "polygon-clipping";
import { sizedArea, SHAPE_KINDS, type ShapeBoxOptions, type ShapeKind } from "../src/shapeBox.ts";
import { shapeBox, near, rust } from "./rustGen.ts";
import { shapeOutline } from "./camParts.ts";

const file = new URL("./fixtures/shapebox-cases.json.gz", import.meta.url);
// small boxes without kerf keep the file small; kerf (rounded corners on every tab) in a few cases
const base = { h: 45, t: 3, kerf: 0, finger: 10, lid: true, rim: 3, bend: 9, tool: 0 };

test("shape boxes: pinned result for Rust (shapebox-cases.json.gz)", () => {
  const outlines: { kind: string; points: number; want: unknown }[] = [];
  for (const kind of SHAPE_KINDS) if (kind !== "letter" && kind !== "custom") outlines.push({ kind, points: 5, want: JSON.parse(JSON.stringify(shapeOutline(kind))) });
  for (const points of [3, 4, 7, 8.5, 12, 15]) outlines.push({ kind: "star", points, want: JSON.parse(JSON.stringify(shapeOutline("star", points))) });

  const boxes: { name: string; kind?: string; points?: number; w?: number; d?: number; job: { o: ShapeBoxOptions }; want: unknown }[] = [];
  const add = (name: string, o: ShapeBoxOptions, from?: { kind: ShapeKind; points?: number; w: number; d: number }) => {
    boxes.push({ name, ...(from ? { kind: from.kind, points: from.points ?? 5, w: from.w, d: from.d } : {}), job: { o }, want: null });
  };
  const of = (kind: ShapeKind, w: number, d = 0, points = 5) => ({ area: sizedArea(shapeOutline(kind, points), w, d), from: { kind, points, w, d } });
  const box = (name: string, kind: ShapeKind, wall: "flex" | "segments", more: Partial<ShapeBoxOptions> = {}, w = 85, d = 0, points = 5) => {
    const s = of(kind, w, d, points);
    add(name, { ...base, wall, area: s.area, ...more }, s.from);
  };
  for (const kind of ["circle", "heart", "star", "hexagon", "mitten", "snowman", "tree", "house"] as ShapeKind[]) for (const wall of ["flex", "segments"] as const) box(`${kind} ${wall}`, kind, wall, {}, kind === "heart" ? 110 : 85);
  box("heart flex too small", "heart", "flex");
  box("hexagon flex kerf", "hexagon", "flex", { kerf: 0.1 });
  box("hexagon segments kerf", "hexagon", "segments", { kerf: 0.15 });
  box("oval flex no lid", "oval", "flex", { lid: false });
  box("bell segments router", "bell", "segments", { tool: 2 });
  box("hexagon segments router kerf", "hexagon", "segments", { tool: 1.5, kerf: 0.1 });
  box("pumpkin flex big bend", "pumpkin", "flex", { bend: 20 });
  box("star 7 segments", "star", "segments", {}, 130, 0, 7);
  box("egg flex stretched", "egg", "flex", {}, 80, 60);
  box("ghost segments thin", "ghost", "segments", { t: 1.5, finger: 6 });
  box("shell flex thick", "shell", "flex", { t: 6, h: 50, finger: 15 }, 110);
  box("acorn flex too narrow", "acorn", "flex", {}, 140);
  box("acorn segments softened", "acorn", "segments");
  box("sweater flex narrow", "sweater", "flex", {}, 120);
  box("sweater flex wide", "sweater", "flex", { bend: 5, h: 32 }, 200);
  box("triangle segments", "triangle", "segments", { rim: 0.5 });
  box("square flex", "square", "flex", { lid: false });
  box("mushroom segments wide rim", "mushroom", "segments", { rim: 8 }, 110);
  box("mushroom segments too narrow", "mushroom", "segments", { rim: 8 });
  box("circle too low flex", "circle", "flex", { h: 15 });
  box("circle too low segments", "circle", "segments", { h: 10 });
  box("circle router with flex", "circle", "flex", { tool: 3 });
  box("circle tool too thick", "circle", "segments", { tool: 2.5 });
  box("circle too small", "circle", "flex", {}, 12);
  box("circle short fingers", "circle", "segments", { finger: 1 });
  add("no shape", { ...base, wall: "flex", area: [] });
  add("thin strip", { ...base, wall: "segments", area: sizedArea([[[[0, 0], [100, 0], [100, 5], [0, 5], [0, 0]]]], 100, 14) });
  const ring = polygonClipping.difference(shapeOutline("circle"), sizedArea(shapeOutline("circle"), 1).map(p => p.map(q => q.map(([x, y]) => [x - 0.5, y - 0.5] as [number, number]))));
  for (const wall of ["flex", "segments"] as const) add(`ring with a hole ${wall}`, { ...base, wall, area: sizedArea(ring, 120) });
  add("two parts", { ...base, wall: "flex", area: [...sizedArea(shapeOutline("circle"), 90), ...sizedArea(shapeOutline("circle"), 8).map(p => p.map(q => q.map(([x, y]) => [x + 100, y] as [number, number])))] });
  // near the limits: flex height, router size, few tabs, many lock knobs, thin material, tight bends, sharp spikes
  box("circle flex just too low", "circle", "flex", { h: 24 });
  box("circle tool just too thick", "circle", "segments", { tool: 2.2 });
  box("circle flex three tabs", "circle", "flex", {}, 34);
  box("circle flex tall", "circle", "flex", { h: 100 }, 60);
  box("circle flex thin", "circle", "flex", { t: 1.5, finger: 6 }, 70);
  box("snowman flex thin", "snowman", "flex", { t: 1.5, finger: 6, bend: 5 }, 70);
  box("star flex tight bend", "star", "flex", { bend: 4 }, 100);
  for (const wall of ["flex", "segments"] as const) add(`sharp spike ${wall}`, { ...base, wall, area: [[[[0, 0], [60, 0], [30, 190], [0, 0]]]] });
  add("two parts small extra", { ...base, wall: "segments", area: [...sizedArea(shapeOutline("hexagon"), 90), ...sizedArea(shapeOutline("circle"), 16).map(p => p.map(q => q.map(([x, y]) => [x + 100, y] as [number, number])))] });
  add("letter L", { ...base, wall: "segments", area: [[[[0, 0], [60, 0], [60, 25], [25, 25], [25, 100], [0, 100], [0, 0]]]] });
  add("odd numbers", { h: 37.3, t: 2.7, kerf: 0.13, finger: 8.8, lid: true, rim: 2.2, bend: 11.5, tool: 0, wall: "flex", area: sizedArea(shapeOutline("heart"), 93.3, 77.7) });
  for (const b of boxes) b.want = JSON.parse(JSON.stringify(shapeBox(b.job.o)));
  assert.ok(boxes.length >= 30 && boxes.filter(b => !(b.want as { error: string }).error).length >= 20);
  const out = JSON.stringify({ outlines, boxes }) + "\n";
  // only Rust makes them now: its answers come in its own field order – the content is compared (numbers to 1e-9);
  // the boxes in LOOSE (as in shapebox.rs) only by Rust's own looser comparison, like `cargo test shapebox`
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  const LOOSE = new Set(["pumpkin flex big bend"]);
  const got = JSON.parse(out), pinned = JSON.parse(gunzipSync(readFileSync(file)).toString());
  near(got.outlines, pinned.outlines, "outlines");
  assert.equal(got.boxes.length, pinned.boxes.length);
  // the boxes are made from the pinned input: the outlines (sin/cos in WebAssembly) may differ in the last digit, and a
  // flex strip would carry that on; the outlines themselves are compared above
  got.boxes.forEach((b: { name: string; job: { o: ShapeBoxOptions } }, i: number) => {
    const p = pinned.boxes[i];
    assert.equal(b.name, p.name);
    near(b.job.o.area, p.job.o.area, `${b.name} input`);
    if (!LOOSE.has(b.name)) { near(JSON.parse(JSON.stringify(shapeBox(p.job.o))), p.want, b.name); return; }
    assert.deepEqual(rust<{ diff: unknown }>("shape_box_check", { job: p.job, want: p.want }), { diff: null }, b.name);
  });
});
