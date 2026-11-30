// Seam layout runs only in Rust (src-tauri/src/seamsplit.rs; pinned when TypeScript did it too and both were the same) and must lay out the same seams – joint
// profile (knob head, neck, pitch; fingers), the errors for cutter and clearance, where knobs and finger runs fit along
// the seam (gaps at crossing seams, holes, thin places, both sides alternately), the dividing line, seams outside the
// part or too close together, seams through cut-outs – for mill, laser and plasma. Pinned in fixtures/seamsplit-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test same_seams
import { near, minCurveRadius } from "./rustGen.ts"; // loads the WebAssembly (splitting runs only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { splitDrawing, defaultSeam, type Seam, type SplitOptions, type SplitKind, type BeamInfo } from "../src/seamSplit.ts";
import { createPolyline, createCircle, MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/seamsplit-cases.json.gz", import.meta.url);
const SEAM_CODES = new Set(["kerf0", "outside", "knobSmall", "fingerSmall", "fingerShallow", "clearBig", "close", "shortSpan", "noRoom", "plain", "hole"]);
const px = (pts: [number, number][]) => pts.map(([x, y]) => ({ x: x * PX, y: y * PX }));
const rectShape = (x0: number, y0: number, x1: number, y1: number, mode: string, extra: Record<string, unknown> = {}) =>
  createPolyline(px([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]), true, mode, extra);
const circle = (x: number, y: number, r: number, mode: string, extra: Record<string, unknown> = {}) => ({ ...createCircle(x * PX, y * PX, r * PX, mode), ...extra });
const plate = () => [rectShape(0, 0, 400, 150, "outside", { millingDepth: -12 }), rectShape(60, 55, 340, 95, "pocket", { millingDepth: -5 }),
  circle(20, 20, 4, "drill", { millingDepth: -12 }), circle(380, 130, 4, "drill", { millingDepth: -12 })];
const frame = () => [rectShape(0, 0, 400, 300, "outside", { millingDepth: -12 }), rectShape(60, 60, 340, 240, "inside", { millingDepth: -12 })];
const disc = () => [circle(200, 200, 190, "outside", { millingDepth: -10 })];
const lshape = () => [createPolyline(px([[0, 0], [500, 0], [500, 120], [140, 120], [140, 400], [0, 400]]), true, "outside", { millingDepth: -9 })];
const sx = (pos: number, o: Partial<Seam> = {}, kind: SplitKind = "mill"): Seam => ({ ...defaultSeam("x", pos, kind), ...o });
const sy = (pos: number, o: Partial<Seam> = {}, kind: SplitKind = "mill"): Seam => ({ ...defaultSeam("y", pos, kind), ...o });

test("seam layout: pinned result for Rust (seamsplit-cases.json.gz)", () => {
  const radii = [0, 3, 6, 0.15, 1.2, 12].flatMap(d => (["mill", "laser", "plasma"] as SplitKind[]).map(kind => ({ d, kind, want: minCurveRadius(d, kind) })));
  const splits: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, shapes: any[], seams: Seam[], kind: SplitKind = "mill", dia = 6, kerf = 0.15) => {
    const beam = (s: any): BeamInfo | null => ({ cut: s.millingMode !== "on-line", fill: false, line: true, kerf, margin: 1 });
    const o: SplitOptions = { bed: { w: 250, h: 200 }, radiusOf: () => dia / 2, kind, ...(kind === "mill" ? {} : { beam }) };
    const r = splitDrawing(shapes, { id: "t", seams }, o);
    const job = { part: r.part, seams, toolDia: r.toolDia, kind: r.kind, shift: r.kerfShift };
    splits.push({ name, job: JSON.parse(JSON.stringify(job)), want: JSON.parse(JSON.stringify({ seams: r.seams, issues: r.issues.filter(i => SEAM_CODES.has(i.code)) })) });
  };
  add("plate puzzle", plate(), [sx(200)]);
  add("plate puzzle not alternating", plate(), [sx(200, { alternate: false })]);
  add("plate two puzzle seams", plate(), [sx(130), sx(270)]);
  add("plate fingers", plate(), [sx(200, { joint: "finger", size: 20, depth: 10 })]);
  add("plate fingers counted", plate(), [sx(200, { joint: "finger", size: 15, depth: 8, count: 3 })]);
  add("plate butt", plate(), [sx(200, { joint: "butt" })]);
  add("plate knobs counted", plate(), [sx(200, { count: 3, size: 18 })]);
  add("plate small spacing", plate(), [sx(200, { spacing: 30, size: 14 })]);
  add("plate knob too small", plate(), [sx(200, { size: 6 })], "mill", 10);
  add("plate fingers too small", plate(), [sx(200, { joint: "finger", size: 3, depth: 2 })], "mill", 8);
  add("plate clearance too big", plate(), [sx(200, { clearance: 4 })]);
  add("plate finger clearance too big", plate(), [sx(200, { joint: "finger", clearance: 3 })]);
  add("plate seam outside", plate(), [sx(450), sy(-20)]);
  add("plate seams too close", plate(), [sx(190), sx(205)]);
  add("plate horizontal seam", plate(), [sy(75)]);
  add("plate cross seams", plate(), [sx(200), sy(75)]);
  add("frame cross seams", frame(), [sx(200), sy(150, { joint: "finger" })]);
  add("frame through hole", frame(), [sx(200)]);
  add("frame grid", frame(), [sx(130), sx(270), sy(100), sy(200)]);
  add("disc puzzle", disc(), [sx(200), sy(200)]);
  add("disc near the edge", disc(), [sx(30)]);
  add("L shape", lshape(), [sx(250), sy(200)]);
  add("L shape short span", lshape(), [sx(70), sy(60, { size: 40 })]);
  add("laser puzzle", plate(), [sx(200, {}, "laser")], "laser");
  add("laser no kerf", plate(), [sx(200, {}, "laser")], "laser", 6, 0);
  add("plasma puzzle", plate(), [sx(200, {}, "plasma")], "plasma", 6, 1.5);
  add("plasma fingers", frame(), [sy(150, { joint: "finger", size: 30, depth: 14 }, "plasma")], "plasma", 6, 1.5);
  add("no seams", plate(), []);
  add("no outline", [rectShape(0, 0, 100, 100, "pocket", { millingDepth: -3 })], [sx(50)]);
  add("thin cutter", plate(), [sx(200, { size: 12 })], "mill", 1.5);
  add("odd numbers", lshape(), [sx(233.3, { size: 21.7, spacing: 77.7, clearance: 0.17 }), sy(177.7, { joint: "finger", size: 13.3, depth: 9.9 })], "mill", 4.7);
  assert.ok(splits.length >= 25);
  const out = JSON.stringify({ radii, splits }) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  // by content (Rust writes the keys in its own order); in WebAssembly sin/cos can differ from native Rust in the last digit,
  // `cargo test` compares exactly
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
