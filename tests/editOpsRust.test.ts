// Dogbones and material thickness are calculated only in Rust (src-tauri/src/editops.rs; src/editor/dogboneCore.ts and
// thicknessCore.ts ask the WebAssembly). Pinned while TypeScript did it too; Rust must still change the same corners and slots – dogbones and T-bones (longer or shorter edge) in
// holes, pockets, outlines and islands, corner angle and edge length limits, radii too big for the edge; slots, tabs and
// rectangular holes widened or narrowed, the model scaled, kerf added, too little room – and suggest the same drawn
// thickness. Compared: the paths of every shape afterwards, the marks and the counts.
// Pinned in fixtures/editops-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test same_edit_ops
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { addDogbones, type BoneOptions } from "../src/editor/dogboneCore.ts";
import { adjustThickness, guessThickness, type ThickOptions } from "../src/editor/thicknessCore.ts";
import { boneSummary, thickSummary } from "../src/editor/editOpsRust.ts";
import { near } from "./rustGen.ts";
import { createPolyline, createCircle, MM_TO_PIXEL as PX } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/editops-cases.json.gz", import.meta.url);
let n = 0;
const poly = (pts: [number, number][], mode = "outside", closed = true, more: Record<string, unknown> = {}) => ({ ...createPolyline(pts.map(([x, y]) => ({ x: x * PX, y: y * PX })), closed, mode, more), id: "p" + ++n });
const rect = (x: number, y: number, w: number, h: number, mode: string) => ({ id: "r" + ++n, type: "rect", x: x * PX, y: y * PX, w: w * PX, h: h * PX, rotation: 0, millingMode: mode, millingDepth: -3 });
const circle = (x: number, y: number, r: number, mode: string) => ({ ...createCircle(x * PX, y * PX, r * PX, mode), id: "c" + ++n });
/** panel 100 × 60 mm with three slots (3 mm wide, 8 deep) in the top edge and two tabs (3 mm) on the right */
const panel = (w = 3) => poly([[0, 0], [100, 0], [100, 20], [100 + 6, 20], [100 + 6, 20 + w], [100, 20 + w], [100, 40], [100 + 6, 40], [100 + 6, 40 + w], [100, 40 + w], [100, 60],
  [80 + w, 60], [80 + w, 52], [80, 52], [80, 60], [50 + w, 60], [50 + w, 52], [50, 52], [50, 60], [20 + w, 60], [20 + w, 52], [20, 52], [20, 60], [0, 60]]);

test("dogbones and thickness: pinned result for Rust (editops-cases.json.gz)", () => {
  const bones: { name: string; src: unknown[]; o: BoneOptions; want: unknown; full: unknown }[] = [];
  const addB = (name: string, src: any[], more: Partial<BoneOptions> = {}) => {
    const o: BoneOptions = { kind: "dogbone", tside: "long", radius: 1.5, extra: 0.05, maxAngle: 100, minEdge: 0.5, ...more };
    const s = JSON.parse(JSON.stringify(src));
    // full: the whole shapes afterwards – in the app the dialog takes them from Rust, so every field must be the same
    bones.push({ name, src: s, o, want: JSON.parse(JSON.stringify(boneSummary(addDogbones(s, o)))), full: JSON.parse(JSON.stringify(addDogbones(s, o))) });
  };
  const box = () => [panel(), rect(10, 10, 20, 15, "inside"), rect(40, 10, 30, 30, "pocket"), rect(50, 20, 8, 8, "outside"), circle(85, 15, 5, "inside")];
  addB("panel with holes", box());
  addB("panel T-bone long", box(), { kind: "tbone", tside: "long" });
  addB("panel T-bone short", box(), { kind: "tbone", tside: "short" });
  addB("only right angles", box(), { maxAngle: 80 });
  addB("long edges only", box(), { minEdge: 10 });
  addB("big cutter", box(), { radius: 3 });
  addB("too big for the slots", box(), { radius: 6, extra: 0 });
  addB("no radius", box(), { radius: 0, extra: 0 });
  addB("triangle hole", [poly([[0, 0], [60, 0], [60, 40], [0, 40]]), poly([[10, 10], [40, 12], [20, 30]], "inside")], { maxAngle: 170 });
  addB("star pocket", [poly(Array.from({ length: 10 }, (_, k) => { const a = Math.PI / 2 + k * Math.PI / 5, r = k % 2 ? 12 : 30; return [40 + r * Math.cos(a), 40 + r * Math.sin(a)] as [number, number]; }), "pocket")], { maxAngle: 150 });
  addB("on-line contour", [poly([[0, 0], [30, 0], [30, 20], [0, 20]], "on-line"), poly([[5, 5], [10, 5], [10, 10], [5, 10]], "on-line")]);
  addB("open and round shapes", [poly([[0, 0], [30, 0], [30, 20]], "on-line", false), circle(50, 50, 10, "inside")]);
  addB("clockwise outline", [poly([[0, 0], [0, 40], [60, 40], [60, 25], [30, 25], [30, 15], [60, 15], [60, 0]])]);
  addB("split edges", [poly([[0, 0], [20, 0], [40, 0], [40, 20], [40, 30], [0, 30], [0, 29.999]], "inside")]);
  addB("curves dropped", [poly([[0, 0], [50, 0], [50, 30], [0, 30]], "inside", true, { bez: [{ x: 0, y: 0 }] })]);
  addB("odd numbers", box(), { radius: 1.27, extra: 0.03, maxAngle: 95.5, minEdge: 0.7 });
  // near the limits (from fault checks)
  const plate = () => poly([[-20, -20], [140, -20], [140, 100], [-20, 100]]);
  addB("tiny cutter", box(), { radius: 0.02, extra: 0 });
  addB("almost straight corner", [poly([[0, 0], [40, 0], [80, 1.75], [80, 40], [0, 40]], "inside")], { maxAngle: 179 });
  addB("tiny steps", [poly([[0, 0], [30, 0], [30, 0.05], [30.05, 0.05], [30.05, 20], [0, 20]], "inside")], { minEdge: 0, radius: 0.5, extra: 0 });
  addB("spike back along an edge", [poly([[0, 0], [40, 0], [40, 20], [20, 20], [30, 20], [0, 20.0001]], "inside")]);
  addB("narrow slot hole", [plate(), poly([[10, 10], [20, 10], [20, 14.15], [10, 14.15]], "inside")]);
  addB("inside-mode island in a pocket", [plate(), poly([[0, 0], [100, 0], [100, 60], [0, 60]], "pocket"), poly([[30, 20], [60, 20], [60, 40], [30, 40]], "inside")]);
  addB("nearly double points", [poly([[0, 0], [30, 0], [30.007, 0], [30.007, 20], [15, 20.007], [0, 20]], "inside")]);
  // shapes as they come from the app (more fields, curves, other kinds): the whole shapes must stay the same field for field
  const appShapes = () => [
    poly([[0, 0], [90, 0], [90, 50], [0, 50]], "outside", true, { laserLayerId: "L2", toolId: "t3", groupId: "g-1", millingDepth: -6, cutDir: "cw", gen: { kind: "box", run: 3, o: { w: 90 } }, source: "Box" }),
    { ...rect(10, 10, 20, 12, "inside"), rotation: 30, toolId: "t1", plasmaCutId: "pc1", tabs: { count: 2, w: 3 } },
    poly([[50, 10], [80, 10], [80, 40], [50, 40]], "pocket", true, { bez: [{ x: 50 * PX, y: 10 * PX, ho: { x: 60 * PX, y: 10 * PX } }, { x: 80 * PX, y: 40 * PX, hi: { x: 80 * PX, y: 30 * PX }, smooth: true }],
      textPath: { pts: [{ x: 50 * PX, y: 10 * PX }, { x: 80 * PX, y: 40 * PX }], text: "Hi" }, laserOverride: { power: 40, speed: 900 } }),
    { id: "a" + ++n, type: "arc", x: 5 * PX, y: 45 * PX, w: 20 * PX, h: 0, midX: 15 * PX, midY: 48 * PX, millingMode: "on-line" },
    { id: "l" + ++n, type: "line", x: 60 * PX, y: 45 * PX, w: 25 * PX, h: 2 * PX, millingMode: "on-line", laserLayerId: "L1" },
    circle(85, 5, 2, "inside"),
  ];
  addB("shapes from the app", appShapes());
  addB("shapes from the app, T-bones", appShapes(), { kind: "tbone", tside: "short", radius: 2 });
  const thick: { name: string; src: unknown[]; o: ThickOptions; want: unknown; full: unknown; guess: unknown }[] = [];
  const addT = (name: string, src: any[], more: Partial<ThickOptions> = {}) => {
    const o: ThickOptions = { from: 3, to: 3.6, tol: 0.25, slots: true, tabs: true, holes: true, scale: 100, kerf: 0, ...more };
    const s = JSON.parse(JSON.stringify(src));
    const guess = guessThickness(s);
    thick.push({ name, src: s, o, want: JSON.parse(JSON.stringify(thickSummary(adjustThickness(s, o)))), full: JSON.parse(JSON.stringify(adjustThickness(s, o))), guess });
  };
  const model = () => [panel(), rect(30, 20, 3, 20, "inside"), rect(60, 20, 20, 3, "inside"), rect(10, 30, 5, 5, "inside"), circle(90, 10, 4, "inside")];
  addT("3 to 3.6", model());
  addT("3 to 2.4", model(), { to: 2.4 });
  addT("slots only", model(), { tabs: false, holes: false });
  addT("tabs only", model(), { slots: false, holes: false });
  addT("holes only", model(), { slots: false, tabs: false });
  addT("tight tolerance", model(), { tol: 0.01 });
  addT("drawn for 3.2", [panel(3.2), rect(30, 20, 3.2, 20, "inside")], { from: 3, to: 4 });
  addT("much thicker", model(), { to: 8 });
  addT("scaled", model(), { scale: 110 });
  addT("kerf", model(), { kerf: 0.15 });
  addT("kerf only", model(), { to: 3, kerf: 0.2 });
  addT("nothing matches", model(), { from: 5 });
  addT("clockwise panel", [poly([[0, 0], [0, 60], [20, 60], [20, 52], [23, 52], [23, 60], [100, 60], [100, 0]])], { to: 4 });
  addT("panel as hole", [poly([[-10, -10], [120, -10], [120, 80], [-10, 80]]), panel()], { to: 3.5 });
  addT("slots too close to widen", [poly([[0, 0], [60, 0], [60, 30], [28, 30], [28, 22], [25, 22], [25, 30], [23, 30], [23, 22], [20, 22], [20, 30], [0, 30]])], { to: 8 });
  const tilt = Math.tan(5 * Math.PI / 180) * 8;
  addT("slanted slot walls", [poly([[0, 0], [60, 0], [60, 30], [33, 30], [33 - tilt, 22], [30 + tilt, 22], [30, 30], [0, 30]])]);
  addT("shallow slot", [poly([[0, 0], [60, 0], [60, 30], [33, 30], [33, 29.5], [30, 29.5], [30, 30], [0, 30]])]);
  addT("slot next to a corner", [poly([[0, 0], [60, 0], [60, 30], [60 - 0.33 - 3, 30], [60 - 0.33 - 3, 22], [60 - 0.33, 22], [60 - 0.33, 30]].reverse().concat([[0, 30]]) as [number, number][])]);
  addT("wide slot", [poly([[0, 0], [60, 0], [60, 30], [41, 30], [41, 20], [30, 20], [30, 30], [0, 30]])], { from: 11, to: 12 });
  addT("drawn for 3.1", [panel(3.1)], { from: 3.1, to: 3.6 });
  addT("only circles", [circle(10, 10, 5, "inside")]);
  addT("odd numbers", model(), { from: 3.05, to: 3.47, tol: 0.17, scale: 97.5, kerf: 0.07 });
  // limit cases: walls leaning just over / under the 4° the walls may be off, room just under / over the 0.05 mm extra
  const lean = (deg: number) => {
    const t = Math.tan(deg * Math.PI / 180) * 8;
    return [poly([[0, 0], [60, 0], [60, 30], [33 + t, 30], [33, 22], [30, 22], [30 + t, 30], [0, 30]])];
  };
  addT("leaning slot 5°", lean(5));
  addT("leaning slot 3.5°", lean(3.5));
  const nearCorner = (room: number) => [poly([[0, 0], [60, 0], [60, 30], [60 - room, 30], [60 - room, 22], [57 - room, 22], [57 - room, 30], [0, 30]])];
  addT("room 0.32 mm by the corner", nearCorner(0.32));
  addT("room 0.4 mm by the corner", nearCorner(0.4));
  addT("shapes from the app, scaled", appShapes(), { scale: 120 });
  addT("shapes from the app, scaled down with kerf", appShapes(), { scale: 85, kerf: 0.1, to: 2.5 });
  addT("shapes from the app", appShapes(), { from: 12, to: 14, tol: 0.5 });
  const out = JSON.stringify({ bones, thick }) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
