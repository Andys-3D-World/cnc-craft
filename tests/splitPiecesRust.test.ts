// Splitting a drawing into pieces runs only in Rust (src-tauri/src/splitpieces.rs; splitDrawing in src/seamSplit.ts asks the
// WebAssembly build). The answers were pinned when TypeScript still split too and both gave the same; Rust must still make the same pieces – outlines, shapes kept whole or cut at a seam (areas, lines, facing), islands of pockets,
// the room each piece needs and the messages – for mill, laser and plasma. This test pins the TypeScript answers in
// tests/fixtures/splitpieces-cases.json.gz; `cargo test same_pieces` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/splitPiecesRust.test.ts
import { near } from "./rustGen.ts"; // loads the WebAssembly (splitting runs only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { piecesFromSummary, splitDrawing, splitJobForRust, splitSummary, defaultSeam, type Seam, type SplitOptions, type SplitKind, type BeamInfo } from "../src/seamSplit.ts";
import { createPolyline, createCircle, MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/splitpieces-cases.json.gz", import.meta.url);
let n = 0;
const px = (pts: [number, number][]) => pts.map(([x, y]) => ({ x: x * PX, y: y * PX }));
const poly = (pts: [number, number][], closed: boolean, mode: string, extra: Record<string, unknown> = {}) => ({ ...createPolyline(px(pts), closed, mode, extra), id: "s" + ++n });
const rect = (x0: number, y0: number, x1: number, y1: number, mode: string, extra: Record<string, unknown> = {}) => poly([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], true, mode, extra);
const circle = (x: number, y: number, r: number, mode: string, extra: Record<string, unknown> = {}) => ({ ...createCircle(x * PX, y * PX, r * PX, mode), ...extra, id: "s" + ++n });
const img = (pts: [number, number][]) => {
  const s: any = { id: "s" + ++n, type: "image", points: px(pts), x: 0, y: 0, w: 0, h: 0, img: { src: "", overscan: 2 } };
  const xs = s.points.map((p: any) => p.x), ys = s.points.map((p: any) => p.y);
  s.x = Math.min(...xs); s.y = Math.min(...ys); s.w = Math.max(...xs) - s.x; s.h = Math.max(...ys) - s.y;
  return s;
};
const sx = (pos: number, o: Partial<Seam> = {}, kind: SplitKind = "mill"): Seam => ({ ...defaultSeam("x", pos, kind), ...o });
const sy = (pos: number, o: Partial<Seam> = {}, kind: SplitKind = "mill"): Seam => ({ ...defaultSeam("y", pos, kind), ...o });

test("split into pieces: pinned result for Rust (splitpieces-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, shapes: any[], seams: Seam[], kind: SplitKind = "mill", bed = { w: 250, h: 200 }, dia = 6, kerf = 0.15) => {
    const radiusOf = (v: { mode: string; toolId?: string; depth: number }) => (v.toolId === "small" ? 1.5 : v.mode === "on-line" ? Math.min(dia / 2, 0.5 + Math.abs(v.depth) * 0.3) : dia / 2);
    const laserBeam = (s: any): BeamInfo | null => s.type === "image" ? { cut: false, fill: false, line: false, kerf, margin: 2 }
      : s.laserLayerId === "eng" ? { cut: false, fill: false, line: true, kerf, margin: 0.5 }
        : s.laserLayerId === "fill" ? { cut: false, fill: true, line: true, kerf, margin: 1 }
          : s.laserLayerId === "off" ? null : { cut: true, fill: false, line: true, kerf, margin: 1.5 };
    const plasmaBeam = (s: any): BeamInfo | null => {
      const onLine = (s.millingMode || "outside") === "on-line";
      return { cut: !onLine, fill: false, line: true, kerf: 1.2, margin: onLine ? 0 : 0.6 + 4 };
    };
    const o: SplitOptions = { bed, radiusOf, kind, fallbackDepth: -3, ...(kind === "laser" ? { beam: laserBeam } : kind === "plasma" ? { beam: plasmaBeam } : {}) };
    const setup = { id: "t", seams };
    const job = splitJobForRust(shapes, setup, o);
    const r = splitDrawing(shapes, setup, o);
    cases.push({ name, job, want: splitSummary(r) });
    // in the app the pieces are built from Rust's answer (piecesFromSummary): built from the window's answer they must be the
    // pieces splitDrawing made – the same shapes with all their settings, the same groups (new ids)
    const back = piecesFromSummary(JSON.parse(JSON.stringify(splitSummary(r))), shapes);
    assert.ok(back, name + ": rebuilt");
    const norm = (list: any[]) => { const g = new Map<string, number>(); return JSON.parse(JSON.stringify(list.map(x => { const { id: _i, groupId, ...rest } = x;
      return { ...rest, group: groupId === undefined ? -1 : (g.has(groupId) ? g.get(groupId) : (g.set(groupId, g.size), g.size - 1)) }; }))); };
    assert.equal(back!.length, r.pieces.length, name + ": pieces");
    back!.forEach((p, k) => {
      const { shapes: bs, ...bp } = p, { shapes: rs, ...rp } = r.pieces[k];
      assert.deepEqual(JSON.parse(JSON.stringify(bp)), JSON.parse(JSON.stringify(rp)), name + ": piece " + k);
      assert.deepEqual(norm(bs), norm(rs), name + ": shapes of piece " + k);
    });
  };
  const plate = () => [rect(0, 0, 400, 150, "outside", { millingDepth: -12 }), rect(60, 55, 340, 95, "pocket", { millingDepth: -5 }),
    circle(20, 20, 4, "drill", { millingDepth: -12 }), circle(380, 130, 4, "drill", { millingDepth: -12 })];

  add("plate, one puzzle seam", plate(), [sx(200)]);
  add("plate, grid of two seams", plate(), [sx(200), sy(75)]);
  add("plate, finger and butt seams", plate(), [sx(140, { joint: "finger", size: 12, depth: 8 }), sx(280, { joint: "butt" })]);
  add("frame, seam through the hole", [rect(0, 0, 400, 300, "outside", { millingDepth: -12 }), rect(60, 60, 340, 240, "inside", { millingDepth: -12 })], [sx(200), sy(150)], "mill", { w: 300, h: 250 });
  add("pocket with an island and lines over the seam", [rect(0, 0, 400, 200, "outside", { millingDepth: -10 }), rect(40, 40, 360, 160, "pocket", { millingDepth: -4 }),
    rect(180, 80, 220, 120, "outside", { millingDepth: -4 }), poly([[20, 180], [380, 175]], false, "on-line", { millingDepth: -1 }),
    poly([[20, 15], [120, 15]], false, "on-line", { millingDepth: -1, groupId: "g1" }), poly([[300, 15], [380, 15]], false, "on-line", { millingDepth: -1, groupId: "g1" })], [sx(200)]);
  add("engraved ring over the seam and a ring starting inside", [rect(0, 0, 400, 200, "outside", { millingDepth: -10 }),
    poly([[150, 50], [250, 50], [250, 150], [150, 150]], true, "on-line", { millingDepth: -1 }), poly([[230, 60], [170, 60], [170, 140], [230, 140]], true, "on-line", { millingDepth: -0.5 })], [sx(200)]);
  add("facing across the seam", [rect(0, 0, 300, 120, "outside", { millingDepth: -8 }), rect(-5, -5, 305, 125, "face", { millingDepth: -0.5 })], [sx(150)]);
  add("drill and chamfer over the seam", [rect(0, 0, 300, 120, "outside", { millingDepth: -8, ops: [{ kind: "chamfer", depth: -1, chamferW: 1 }] }), circle(150, 60, 3, "drill", { millingDepth: -8 }),
    rect(100, 30, 200, 90, "inside", { millingDepth: -8, ops: [{ kind: "chamfer", depth: -0.5, chamferW: 0.8 }] })], [sx(150)]);
  add("fluted line over the seam", [rect(0, 0, 300, 120, "outside", { millingDepth: -8 }), poly([[20, 60], [150, 70], [280, 60]], false, "on-line", { millingDepth: -2, flute: true, fluteIn: 15, fluteOut: 10, fluteStart: 20, fluteEnd: 40, fluteEase: "linear" })], [sx(150)]);
  add("tool from the shape, finish allowance", [rect(0, 0, 300, 120, "outside", { millingDepth: -8, toolId: "small", finishAllow: 0.2, tabN: 4, leadIn: 2 }), rect(50, 30, 250, 90, "pocket", { millingDepth: -3, toolId: "small" })], [sx(150)]);
  add("disc", [circle(200, 200, 190, "outside", { millingDepth: -10 }), circle(200, 200, 30, "inside", { millingDepth: -10 })], [sx(200), sy(200)], "mill", { w: 230, h: 230 });
  add("L shape, pieces that do not fit", [poly([[0, 0], [500, 0], [500, 120], [140, 120], [140, 400], [0, 400]], true, "outside", { millingDepth: -9 })], [sx(250), sy(200)], "mill", { w: 200, h: 150 });
  add("seams outside and too close", plate(), [sx(-20), sx(198), sx(204), sy(500)]);
  add("only open lines: no outline", [poly([[0, 0], [100, 0]], false, "on-line")], [sx(50)]);
  add("laser: outline, engraving, fill, images, cut direction", [rect(0, 0, 300, 150, "outside", { laserLayerId: "cut", cutDir: "cw" }),
    poly([[20, 75], [280, 80]], false, "on-line", { laserLayerId: "eng" }), rect(100, 40, 200, 110, "outside", { laserLayerId: "fill" }),
    img([[120, 10], [180, 10], [180, 30], [120, 30]]), img([[130, 120], [175, 112], [180, 140], [135, 146]]), rect(10, 10, 30, 30, "outside", { laserLayerId: "off" })], [sx(150, {}, "laser")], "laser");
  add("laser without kerf", [rect(0, 0, 300, 150, "outside", { laserLayerId: "cut" })], [sx(150, {}, "laser")], "laser", { w: 250, h: 200 }, 6, 0);
  // limit cases (found with a fault check on splitpieces.rs)
  const butt = (pos: number) => sx(pos, { joint: "butt" });
  add("contour a little less deep than the part", [rect(0, 0, 300, 120, "outside", { millingDepth: -12 }), rect(100, 30, 200, 90, "inside", { millingDepth: -11.7 })], [sx(150)]);
  add("3 x 3 grid, middle piece without original corners", [rect(130, 130, 170, 170, "inside", { millingDepth: -10, tabN: 2 }), rect(0, 0, 300, 300, "outside", { millingDepth: -10, tabN: 4 })], [sx(100), sx(200), sy(100), sy(200)], "mill", { w: 300, h: 300 });
  add("counterbore next to the seam", [rect(0, 0, 300, 120, "outside", { millingDepth: -10 }), circle(146, 60, 2, "drill", { millingDepth: -10, ops: [{ kind: "cbore", depth: -2, cboreD: 10 }] })], [butt(150)]);
  add("drill just next to the seam", [rect(0, 0, 300, 120, "outside", { millingDepth: -10 }), circle(146.8, 60, 3, "drill", { millingDepth: -10 }), circle(153.4, 30, 3, "drill", { millingDepth: -10 })], [butt(150)]);
  add("pocket 0.01 mm over the seam", [rect(0, 0, 300, 120, "outside", { millingDepth: -10 }), rect(100, 50, 150.01, 60, "pocket", { millingDepth: -3 })], [butt(150)]);
  add("line between the knobs", [rect(0, 0, 400, 200, "outside", { millingDepth: -10 }), poly([[197, 10], [197, 190]], false, "on-line", { millingDepth: -1 })], [sx(200)]);
  add("hole far from the seam", [rect(0, 0, 300, 120, "outside", { millingDepth: -10 }), rect(30, 30, 60, 60, "inside", { millingDepth: -10 }), circle(250, 60, 10, "inside", { millingDepth: -10 })], [sx(150)]);
  add("shallow inside contour over the seam", [rect(0, 0, 300, 120, "outside", { millingDepth: -10 }), rect(100, 30, 200, 90, "inside", { millingDepth: -3 })], [butt(150)]);
  add("pocket only near a piece", [rect(0, 0, 300, 120, "outside", { millingDepth: -10 }), rect(100, 20, 149, 100, "pocket", { millingDepth: -3 }), poly([[100, 110], [200, 110]], false, "on-line", { millingDepth: -1 })], [butt(150)]);
  add("piece inside an island", [rect(0, 0, 400, 200, "outside", { millingDepth: -10 }), rect(40, 40, 360, 160, "pocket", { millingDepth: -4 }), rect(150, 20, 250, 180, "outside", { millingDepth: -4 })], [butt(190), butt(210)], "mill", { w: 300, h: 250 });
  add("line running along the seam", [rect(0, 0, 300, 160, "outside", { millingDepth: -10 }), poly([[110, 30], [170, 30], [170, 40], [149, 40], [149, 150]], false, "on-line", { millingDepth: -8 })], [butt(150)]);
  add("laser: skewed image, image just over the seam, ccw", [rect(0, 0, 300, 150, "outside", { laserLayerId: "cut", cutDir: "ccw" }),
    img([[120, 10], [180, 15], [180, 35], [120, 30]]), img([[100, 60], [150.1, 60], [150.1, 80], [100, 80]])], [sx(150, { joint: "butt" }, "laser")], "laser");
  add("plasma: outline and a line", [rect(0, 0, 300, 150, "outside"), rect(120, 50, 180, 100, "inside"), poly([[10, 140], [290, 140]], false, "on-line")], [sx(150, {}, "plasma")], "plasma");

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  // by content (Rust writes the keys in its own order); in WebAssembly sin/cos can differ from native Rust in the last digit,
  // `cargo test` compares exactly
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
