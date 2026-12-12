// REFERENCE G-CODE OF THE APP for the twin test of the native trial app (native/src/gcode.rs).
// Runs the app's own pipeline in node: the same startup loaders (tool library, laser layers, plasma cuts, settings),
// the project merge of tools/layers/cuts, then generateGcodeFull() of src/cam.ts inside withPost() – exactly what
// "Save G-code" does (exportGcodeToFile) before the file dialog. Rust (as WebAssembly) builds the jobs and the
// G-code, as in the browser preview; tests/gcodeWasm.test.ts shows the app's native build gives the same programs.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`, which `npm test` also runs):
//   node native/tests/gcode-fixtures.ts
// writes native/tests/fixtures/gcode-twins.json; `cd native && cargo test --release gcode` compares.
// Each case runs in its own node process: several app modules read their settings once, when they are loaded.
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

type Settings = Record<string, string>;
interface Case { name: string; lang: string; settings: Settings; project: Record<string, unknown> }

// ------------------------------------------------------------------ the cases (small projects, world pixels = mm × 2)
const P = 2;
const pt = (x: number, y: number) => ({ x: x * P, y: y * P });
const rectPts = (x0: number, y0: number, x1: number, y1: number) => [pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)];
const poly = (id: string, pts: { x: number; y: number }[], closed: boolean, mode: string, extra: Record<string, unknown> = {}) => {
  const xs = pts.map(p => p.x), ys = pts.map(p => p.y);
  const x = Math.min(...xs), y = Math.min(...ys);
  return { id, type: "polyline", points: pts, closed, x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y, rotation: 0, millingMode: mode, millingDepth: -2, ...extra };
};
const circle = (id: string, cx: number, cy: number, r: number, mode: string, extra: Record<string, unknown> = {}) =>
  ({ id, type: "circle", x: cx * P, y: cy * P, w: r * P, h: r * P, rotation: 0, millingMode: mode, millingDepth: -2, ...extra });
const project = (mode: string, shapes: unknown[], extra: Record<string, unknown> = {}) =>
  ({ format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes, machineMode: mode, ...extra });

const ownTools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, rampAngle: 3 },
  { id: "a2", name: "Flat 2 mm", type: "endmill", diameter: 2, shankDia: 3.175, flutes: 2, stepZ: 0.5, feedrate: 600, rpm: 20000, plungeFeed: 200 },
  { id: "a3", name: "V 90°", type: "vbit", diameter: 6, angle: 90, tipDia: 0.1, flutes: 1, stepZ: 1, feedrate: 800, rpm: 18000 },
]);
const custom: Settings = {
  cnc_craft_tool_library: ownTools,
  cnc_craft_active_tool_id: "a1",
  cnc_craft_tool_settings: JSON.stringify({ minRpm: 0, maxRpm: 18000, maxFeed: 3000, material: "alu" }),
  cnc_craft_arc_fit: JSON.stringify({ on: true, tol: 0.02 }),
  cnc_craft_feed_adapt: JSON.stringify({ on: true, minPct: 60 }),
  cnc_craft_spindle_invert: "1",
  cnc_craft_mill_spindle: JSON.stringify({ m8: true, wait: 5 }),
  cnc_craft_gcode_lines: JSON.stringify({ mill: { start: "M7", end: "M9" }, laser: { start: "M8", between: "G4 P0.5", end: "M9" } }),
  cnc_craft_post: JSON.stringify({ id: "grbl", inch: false, toolTable: true }),
  cnc_craft_laser_settings: JSON.stringify({ sMax: 255, dynamic: false, avoidCut: true, optimizeOrder: true, cornerPower: true, cornerAccel: 800, cornerMin: 30, kerf: 0.1 }),
  cnc_craft_plasma_settings: JSON.stringify({ safeZ: 12, useZ: true, probe: true, probeOffset: -2, probeDist: 50, overcut: 2, thc: "none", antiDive: 5, smallHole: 30, holeSpeed: 50 }),
  cnc_craft_active_plasma_cut: "P2",
};

// with stored layers and cuts (without them the app starts with its defaults and saves the default settings too)
const ownLists: Settings = {
  ...custom,
  cnc_craft_laser_layers: JSON.stringify([
    { id: "L1", name: "Schneiden", color: "#ff4040", mode: "line", power: 80, speed: 400, passes: 2, air: true },
    { id: "L7", name: "Gravur", color: "#3d8bff", mode: "fill", power: 35, speed: 2500, passes: 1, interval: 0.2 },
  ]),
  cnc_craft_active_laser_layer: "L7",
  cnc_craft_plasma_cuts: JSON.stringify([
    { id: "P1", name: "3 mm", color: "#ff4040", speed: 2000, kerf: 1.6, pierceHeight: 3.8, pierceDelay: 0.4, cutHeight: 1.5, leadIn: 3, thickness: 3, amps: 40 },
    { id: "P2", name: "5 mm", color: "#3d8bff", speed: 1200, kerf: 1.8, pierceHeight: 4, pierceDelay: 0.7, cutHeight: 1.5, leadIn: 4, thickness: 5, amps: 45 },
  ]),
};
// own stock 100 × 80 × 10 with a used strip (y 40–60), tool rack (M6 T<n>) on the saved machine
const stockPlate = (extra: Record<string, unknown> = {}) => JSON.stringify({ w: 100, h: 80, x: 0, y: 0, thick: 10, own: true, cell: 0.5, used: "16000,8000", jobs: [], undo: null, undos: [], ...extra });
const rack: Settings = {
  cnc_craft_tool_library: ownTools, cnc_craft_active_tool_id: "a1",
  cnc_craft_machine_profile_mill: JSON.stringify({ id: "m1", name: "Router", kind: "mill", w: 400, h: 300 }),
  cnc_craft_magazine: JSON.stringify({ "m1|Router": { kind: "rack", slots: [] } }),
  cnc_craft_stock_mill: stockPlate(),
};
const image = { id: "i1", type: "image", x: 200, y: 200, w: 40, h: 30, rotation: 0, img: { src: "", raster: { method: "dither" } } };
const rectOut = poly("r1", rectPts(20, 20, 80, 60), true, "outside", { millingDepth: -3 });
const CASES: Case[] = [
  { name: "mill-rect-outside", lang: "en", settings: {}, project: project("mill", [rectOut]) },
  { name: "mill-rect-inside", lang: "en", settings: {}, project: project("mill", [poly("r2", rectPts(10, 10, 50, 40), true, "inside", { millingDepth: -4.5 })]) },
  { name: "mill-rect-pocket", lang: "en", settings: {}, project: project("mill", [poly("r3", rectPts(10, 10, 40, 30), true, "pocket")]) },
  { name: "mill-circle", lang: "en", settings: {}, project: project("mill", [circle("c1", 60, 50, 20, "outside", { millingDepth: -3 }), circle("c2", 60, 50, 6, "inside")]) },
  { name: "mill-line-online", lang: "en", settings: {}, project: project("mill", [poly("l1", [pt(5, 5), pt(60, 25), pt(90, 10)], false, "on-line", { millingDepth: -1 })]) },
  { name: "mill-two-tools-de", lang: "de", settings: {}, project: project("mill", [rectOut, circle("c3", 120, 40, 5, "inside", { toolId: "t2" })]) },
  { name: "mill-own-settings", lang: "de", settings: custom, project: project("mill", [rectOut, circle("c4", 130, 50, 8, "pocket", { toolId: "a2" }), circle("c5", 30, 100, 10, "outside")]) },
  { name: "mill-project-tool", lang: "en", settings: {}, project: project("mill", [circle("c6", 50, 50, 12, "outside", { toolId: "p9" })],
    { tools: [{ id: "p9", name: "Project 4 mm", type: "endmill", diameter: 4, flutes: 2, stepZ: 1, feedrate: 900, rpm: 15000 }] }) },
  { name: "laser-bed", lang: "en", settings: {}, project: project("laser", [
    poly("s1", rectPts(10, 10, 60, 40), true, "outside", { laserLayerId: "L1" }),
    circle("s2", 35, 25, 6, "inside", { laserLayerId: "L1" }),
    poly("s3", rectPts(70, 10, 100, 30), true, "outside", { laserLayerId: "L2" }),
    poly("s4", [pt(10, 60), pt(80, 70)], false, "on-line", { laserLayerId: "L3" })]) },
  { name: "laser-own-settings", lang: "de", settings: custom, project: project("laser", [
    poly("s5", rectPts(10, 10, 60, 40), true, "outside", { laserLayerId: "L1" }), circle("s6", 35, 25, 6, "inside", { laserLayerId: "L1" })]) },
  { name: "plasma-bed", lang: "en", settings: {}, project: project("plasma", [
    poly("q1", rectPts(20, 20, 120, 80), true, "outside", { plasmaCutId: "P1" }), circle("q2", 70, 50, 12, "inside", { plasmaCutId: "P1" })]) },
  { name: "plasma-own-settings", lang: "de", settings: custom, project: project("plasma", [
    poly("q3", rectPts(20, 20, 120, 80), true, "outside"), circle("q4", 50, 50, 4, "inside")]) },
  { name: "two-beds-second-laser", lang: "en", settings: {}, project: project("mill", [rectOut, circle("s7", 40, 40, 10, "outside", { laserLayerId: "L1" })],
    { beds: [{ name: "Milling", done: false, n: 1, mode: "mill" }, { name: "Laser", done: false, n: 1, mode: "laser" }], activeBed: 1 }) },
  { name: "laser-own-layers", lang: "en", settings: ownLists, project: project("laser", [
    poly("s8", rectPts(10, 10, 60, 40), true, "outside", { laserLayerId: "L1" }), circle("s9", 35, 25, 6, "inside"),
    poly("s10", rectPts(70, 10, 100, 30), true, "outside", { laserLayerId: "L7" })]) },
  { name: "plasma-own-cuts", lang: "en", settings: ownLists, project: project("plasma", [
    poly("q5", rectPts(20, 20, 120, 80), true, "outside", { plasmaCutId: "P2" }), circle("q6", 50, 50, 10, "inside"), circle("q7", 90, 50, 3, "inside")]) },
  { name: "mill-stock-rack", lang: "de", settings: rack, project: project("mill", [
    rectOut, circle("c8", 130, 50, 8, "pocket", { toolId: "a2" }), circle("c9", 60, 20, 5, "outside", { millingDepth: -12 })]) },
  { name: "mill-stock-no-skip", lang: "en", settings: { ...rack, cnc_craft_stock_options: JSON.stringify({ margin: 1, show: true, skipUsed: false }) },
    project: project("mill", [rectOut, circle("c10", 60, 20, 5, "outside", { millingDepth: -12 })]) },
  { name: "mill-all-on-used", lang: "en", settings: rack, project: project("mill", [poly("r4", rectPts(20, 45, 60, 55), true, "outside")]) },
  { name: "mill-with-image", lang: "en", settings: {}, project: project("mill", [image, circle("c11", 30, 30, 10, "outside")]) },
  { name: "mill-only-image", lang: "en", settings: {}, project: project("mill", [image]) },
  { name: "plasma-with-image", lang: "en", settings: {}, project: project("plasma", [image, circle("q8", 30, 30, 10, "outside")]) },
  { name: "empty-bed", lang: "en", settings: {}, project: project("mill", []) },
  // keep-out zones (clamps): rapids over a zone are raised, cuts into a zone are reported
  { name: "mill-keep-out", lang: "en", settings: {}, project: project("mill", [
    poly("k1", rectPts(10, 10, 40, 40), true, "outside"), poly("k2", rectPts(120, 10, 150, 40), true, "outside", { millingDepth: -4 }),
    poly("z1", rectPts(70, 0, 90, 60), true, "outside", { keepOut: { height: 20, margin: 5 } })]) },
  { name: "mill-keep-out-hits-de", lang: "de", settings: custom, project: project("mill", [
    poly("k3", rectPts(10, 10, 60, 50), true, "outside"), circle("k4", 100, 30, 8, "pocket", { toolId: "a2" }),
    circle("z2", 55, 30, 10, "outside", { keepOut: true }), poly("z3", rectPts(70, 20, 80, 40), true, "outside", { keepOut: { height: "x", margin: -1 } })]) },
  { name: "laser-keep-out", lang: "en", settings: {}, project: project("laser", [
    poly("k5", rectPts(10, 10, 40, 40), true, "outside", { laserLayerId: "L1" }), poly("z4", rectPts(50, 10, 60, 40), true, "outside", { keepOut: { height: 10, margin: 2 } })]) },
  // post-processors (only the saved file; "To machine" stays GRBL in mm) and inches
  { name: "mill-post-linuxcnc-table", lang: "en", settings: { ...custom, cnc_craft_post: JSON.stringify({ id: "linuxcnc", inch: false, toolTable: true }), cnc_craft_probe: JSON.stringify({ drOn: 1, drMin: 1 }) },
    project: project("mill", [rectOut, circle("p1", 130, 50, 8, "pocket", { toolId: "a2" }), circle("p2", 30, 100, 10, "outside")]) },
  { name: "mill-post-mach3-pause-de", lang: "de", settings: { cnc_craft_tool_library: ownTools, cnc_craft_active_tool_id: "a1", cnc_craft_post: JSON.stringify({ id: "mach3", toolTable: false }) },
    project: project("mill", [rectOut, circle("p3", 130, 50, 8, "inside", { toolId: "a2" })]) },
  { name: "mill-post-mach4-inch", lang: "en", settings: { ...rack, cnc_craft_post: JSON.stringify({ id: "mach4", inch: true, toolTable: true }) },
    project: project("mill", [rectOut, circle("p4", 130, 50, 8, "pocket", { toolId: "a2" })]) },
  { name: "mill-grbl-inch", lang: "en", settings: { cnc_craft_post: JSON.stringify({ id: "grbl", inch: true }), cnc_craft_arc_fit: JSON.stringify({ on: true, tol: 0.01 }) },
    project: project("mill", [circle("p5", 60, 50, 20, "outside", { millingDepth: -3 }), poly("p6", [pt(5, 5), pt(60, 25), pt(90, 10)], false, "on-line", { millingDepth: -1 })]) },
  { name: "mill-post-unknown-id", lang: "en", settings: { cnc_craft_post: JSON.stringify({ id: "nope", inch: "yes" }) }, project: project("mill", [rectOut]) },
  { name: "laser-post-ignored", lang: "en", settings: { cnc_craft_post: JSON.stringify({ id: "mach3", inch: true }) }, project: project("laser", [
    poly("p7", rectPts(10, 10, 40, 40), true, "outside", { laserLayerId: "L1" })]) },
  // one file per tool (folder): GRBL, LinuxCNC with pause, and a single tool (stays one file)
  { name: "mill-split-grbl-de", lang: "de", settings: { ...custom, cnc_craft_post: JSON.stringify({ id: "grbl", split: true }) },
    project: project("mill", [rectOut, circle("s1", 130, 50, 8, "pocket", { toolId: "a2" }), circle("s2", 30, 100, 10, "outside"), circle("s3", 160, 120, 6, "inside", { toolId: "a3", millingMode: "vcarve" })]) },
  { name: "mill-split-linuxcnc", lang: "en", settings: { cnc_craft_tool_library: ownTools, cnc_craft_active_tool_id: "a1", cnc_craft_post: JSON.stringify({ id: "linuxcnc", split: true }) },
    project: project("mill", [rectOut, circle("s4", 130, 50, 8, "inside", { toolId: "a2" })]) },
  { name: "mill-split-one-tool", lang: "en", settings: { cnc_craft_post: JSON.stringify({ id: "mach3", split: true }) }, project: project("mill", [rectOut]) },
  { name: "mill-split-project-tool", lang: "en", settings: { cnc_craft_post: JSON.stringify({ split: true }) }, project: project("mill", [rectOut, circle("s5", 50, 50, 12, "outside", { toolId: "p9" })],
    { tools: [{ id: "p9", name: "Project 4 mm", type: "endmill", diameter: 4, flutes: 2, stepZ: 1, feedrate: 900, rpm: 15000 }] }) },
  // rotary axis (laser and router: Y wrapped onto the part; plasma unchanged)
  { name: "laser-rotary-roller", lang: "en", settings: { cnc_craft_rotary: JSON.stringify({ on: true, diameter: 70, rollerDia: 25 }) }, project: project("laser", [
    poly("r5", rectPts(10, 10, 60, 40), true, "outside", { laserLayerId: "L1" }), circle("r6", 35, 25, 6, "inside", { laserLayerId: "L1" }), circle("r7", 100, 250, 8, "outside", { laserLayerId: "L2" })]) },
  { name: "mill-rotary-a-along-y-de", lang: "de", settings: { ...custom, cnc_craft_rotary: JSON.stringify({ on: true, axis: "a", kind: "roller", diameter: 40, along: "y", reverse: true }) },
    project: project("mill", [poly("r8", rectPts(10, 10, 50, 40), true, "outside", { millingDepth: -25 }), circle("r9", 80, 30, 6, "pocket", { toolId: "a2" }),
      poly("z5", rectPts(100, 0, 110, 20), true, "outside", { keepOut: { height: 10, margin: 2 } })]) },
  { name: "laser-rotary-hexagon", lang: "en", settings: { cnc_craft_rotary: JSON.stringify({ on: true, axis: "a", kind: "chuck", shape: "poly", sides: 6, flats: 30 }) }, project: project("laser", [
    poly("r10", rectPts(10, 2, 40, 12), true, "outside", { laserLayerId: "L1" }), poly("r11", rectPts(10, 15, 40, 25), true, "outside", { laserLayerId: "L1" })]) },
  { name: "laser-rotary-rect-on-rollers", lang: "en", settings: { cnc_craft_rotary: JSON.stringify({ on: true, shape: "rect" }) }, project: project("laser", [
    poly("r12", rectPts(10, 10, 40, 30), true, "outside", { laserLayerId: "L1" })]) },
  { name: "mill-rotary-cone", lang: "en", settings: { cnc_craft_rotary: JSON.stringify({ on: true, axis: "a", shape: "cone", d0: 60, d1: 40, coneLen: 80 }) }, project: project("mill", [
    poly("r13", rectPts(10, 60, 50, 90), true, "outside", { millingDepth: -1 }), poly("r14", rectPts(70, 60, 120, 90), true, "outside", { millingDepth: -1 })]) },
  { name: "plasma-rotary-on", lang: "en", settings: { cnc_craft_rotary: JSON.stringify({ on: true }), cnc_craft_stock_plasma: stockPlate({ used: "" }) }, project: project("plasma", [
    poly("r15", rectPts(20, 20, 120, 80), true, "outside", { plasmaCutId: "P1" })]) },
  // two-sided milling: program of the front with pin holes; the back is only used for the checks and the onion skin
  { name: "mill-two-sided-pins", lang: "en", settings: { cnc_craft_tool_library: ownTools, cnc_craft_active_tool_id: "a1" }, project: project("mill", [
    poly("f1", rectPts(40, 40, 120, 100), true, "pocket", { millingDepth: -10 }), circle("f2", 160, 70, 15, "outside", { millingDepth: -12, skinH: 0.6 }),
    poly("b1", rectPts(40, 40, 120, 100), true, "pocket", { millingDepth: -10, side: "back" }), circle("b2", 160, 70, 15, "outside", { millingDepth: -12, side: "back" })],
    { beds: [{ name: "", done: false, n: 4, mode: "mill", twoSided: { on: true, flip: "lr", stock: { x: 20, y: 20, w: 200, h: 120 }, thickness: 18, pinsOn: true, pinDia: 6, pinDepth: 4, pins: [{ x: 120, y: 25 }, { x: 120, y: 135 }], pinsAuto: false, pinToolId: "a2" } }], activeBed: 0 }) },
  { name: "mill-two-sided-top-de", lang: "de", settings: { ...custom }, project: project("mill", [
    circle("f3", 100, 80, 20, "outside", { millingDepth: -6 }), circle("b3", 100, 80, 10, "pocket", { millingDepth: -15, side: "back" })],
    { beds: [{ name: "Zweiseitig", done: false, n: 2, mode: "mill", twoSided: { on: true, flip: "fb", zRef: "top", stock: { x: 50, y: 30, w: 100, h: 100 }, thickness: 20, pinsOn: false } }], activeBed: 0 }) },
];

// ------------------------------------------------------------------ one case in this process
async function runCase(c: Case) {
  const SRC = new URL("../../src/", import.meta.url).href;
  registerHooks({
    resolve(spec, ctx, next) {
      if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
        const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
        if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
      }
      return next(spec, ctx);
    },
    load(url, ctx, next) {
      // the whole window is not needed: cam.ts only reads the shapes from it (keep-out zones)
      if (url === SRC + "main.ts") return { format: "module", shortCircuit: true, source: "export const state = { shapes: [] };" };
      if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
      if (url.endsWith(".ts") && url.includes("/src/")) {
        let source = ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
        // the saved machine is loaded by the Rust window (src-ui/mwflow.rs), which does not run here: a setter for it
        if (url.endsWith("/src/ui/machineWizard.ts")) source += "\nexport function __setSaved(m) { saved = m; }\n";
        // the beds live in the Rust window (src-ui/bedst.rs), which does not run here: two-sided setup and the two sides
        // of the active bed as load_beds leaves them (view: front)
        if (url.endsWith("/src/editor/beds.ts")) source += `
export const __bedFix = { two: null, front: [], back: [] };
twoSidedOn = () => !!(__bedFix.two && __bedFix.two.on === true);
bedSetup = () => __bedFix.two;
viewSide = () => "front";
sideShapes = (side) => side === "front" ? __bedFix.front : __bedFix.back;
hiddenShapes = () => __bedFix.back;
`;
        return { format: "module", shortCircuit: true, source };
      }
      return next(url, ctx);
    }
  });
  const g = globalThis as any, store = new Map<string, string>(Object.entries({ ...c.settings, cnc_craft_language: c.lang }));
  g.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
  g.window = g; g.addEventListener = () => {}; g.dispatchEvent = () => true;
  g.CustomEvent = class { type: string; constructor(type: string) { this.type = type; } };
  g.Event = class { type: string; constructor(type: string) { this.type = type; } };
  const data = c.project as any;
  // the bed size comes from the project (load_project_text sets the fields); depth and pocket type as after the start
  const inputs: Record<string, { value: string }> = { "bed-w": { value: String(data.bed.w) }, "bed-h": { value: String(data.bed.h) }, "dim-depth": { value: "-2.0" }, "dim-pocket-strategy": { value: "linear" } };
  const any = (): any => new Proxy(function () {}, { get: (_t, k) => (k === Symbol.toPrimitive ? () => "" : k === "then" ? undefined : any()), apply: () => any(), construct: () => any(), set: () => true });
  g.document = new Proxy({}, { get: (_t, k) => (k === "getElementById" ? (id: string) => inputs[id] ?? null : k === "querySelector" ? () => null : k === "querySelectorAll" ? () => [] : any()) });

  const { loadRustNow } = await import("../../src/wasm/rustNow.ts");
  if (!await loadRustNow(readFileSync(new URL("../../public/wasm/cnc_core.wasm", import.meta.url)))) throw new Error("public/wasm/cnc_core.wasm missing – node scripts/buildWasm.mjs");
  const i18n = await import("../../src/i18n/i18n.ts");
  i18n.initI18n();
  const MM = await import("../../src/machineMode.ts");
  MM.initMachineMode();
  const LL = await import("../../src/laserLayers.ts"); LL.initLaserLayers();
  const PC = await import("../../src/plasmaCuts.ts"); PC.initPlasmaCuts();
  const ST = await import("../../src/stock.ts"); ST.initStock();
  (await import("../../src/feedAdapt.ts")).loadFeedAdapt();
  (await import("../../src/arcFit.ts")).loadArcFit();
  (await import("../../src/post/postSetting.ts")).loadPostSetting();
  const TL = await import("../../src/toolLibrary.ts"); TL.initToolLibrary();
  // opening the project (load_project_text in src-ui/impmgr.rs): take over missing tools, layers, cuts
  const all = data.shapes;
  TL.mergeProjectTools(data.tools, all);
  LL.mergeProjectLayers(data.laserLayers, all);
  PC.mergeProjectCuts(data.plasmaCuts, all);
  // beds (load_beds in src-ui/bedst.rs): with a matching list only the active bed, in its own machine type
  const beds = Array.isArray(data.beds) && data.beds.length && data.beds.reduce((n: number, b: any) => n + b.n, 0) === all.length ? data.beds : null;
  const active = beds ? data.activeBed ?? 0 : 0;
  const start = beds ? beds.slice(0, active).reduce((n: number, b: any) => n + b.n, 0) : 0;
  const bedShapes = beds ? all.slice(start, start + beds[active].n) : all;
  // two-sided (load_beds): shapes with side "back" belong to the back (side removed), the window shows the front
  const back = bedShapes.filter((s: any) => s.side === "back");
  const shapes = back.length ? bedShapes.filter((s: any) => s.side !== "back") : bedShapes;
  for (const s of back) delete s.side;
  const { cleanSetup } = await import("../../src/twoSided.ts");
  const BF = (await import("../../src/editor/beds.ts") as any).__bedFix;
  Object.assign(BF, { two: beds ? cleanSetup(beds[active].twoSided) : null, front: shapes, back });
  const mode = beds?.[active]?.mode ?? data.machineMode ?? "mill";
  MM.setMachineMode(mode);
  // saved machine of this machine type, as load_r in src-ui/mwflow.rs (old single entry only when its kind matches)
  let raw = store.get("cnc_craft_machine_profile_" + mode) || null;
  const old = store.get("cnc_craft_machine_profile");
  if (!raw && old && JSON.parse(old).kind === mode) raw = old;
  const d = raw ? JSON.parse(raw) : null;
  if (d && Number(d.w) > 0 && Number(d.h) > 0) (await import("../../src/ui/machineWizard.ts") as any).__setSaved({ ...d, id: String(d.id || ""), name: String(d.name || "") });
  ST.setStockBed(active);
  (await import("../../src/main.ts") as any).state.shapes = shapes;
  const { withPost } = await import("../../src/post/postExport.ts");
  const cam = await import("../../src/cam.ts");
  const made = await withPost(() => cam.generateGcodeFull(shapes));
  // "To machine" and the simulation: the same without the post-processor (recorded only when it differs)
  const plain = await cam.generateGcodeFull(shapes);
  // the saved file (exportGcodeToFile): the text for the chosen controller and what it logs
  const PE = await import("../../src/post/postExport.ts");
  const fileLog: string[] = [];
  const { postSetting } = await import("../../src/post/postSetting.ts");
  const fileName = PE.postFileName("cnc-auftrag.gcode");
  let file: string | null = null, parts: [string, string][] | undefined;
  if (made.gcode && postSetting.split && made.sectionTools.length > 1) {
    // one file per tool: saveToolFiles in cam.ts up to the folder dialog
    const { rustNow } = await import("../../src/wasm/rustNow.ts");
    const lib = TL.getTools();
    const r = rustNow<{ ok: boolean; why?: string; parts?: { file: string; gcode: string }[] }>("gcode_split_tools", {
      gcode: made.gcode, name: fileName, tools: made.sectionTools.map((tl: any) => ({ num: tl ? lib.indexOf(tl) + 1 : 0, name: tl ? tl.name : "Standard" })),
    });
    parts = [];
    if (!r?.ok || !r.parts) {
      const why = String(r?.why ?? "structure").split(":");
      fileLog.push(i18n.t("post.split.failed", { why: why[0] === "part" ? i18n.t("post.split.why.part", { n: why[1], why: i18n.t("post.split.why." + why[2]) }) : i18n.t("post.split.why.structure") }));
    } else {
      for (const p of r.parts) {
        const g = await PE.postedText(p.gcode, s => fileLog.push(s));
        if (g === null) { parts = []; break; }
        parts.push([p.file, g]);
      }
    }
  } else if (made.gcode) file = await PE.postedText(made.gcode, s => fileLog.push(s));
  return {
    gcode: made.gcode, warnings: made.warnings, notes: made.notes, none: made.none, sections: made.sectionTools.length,
    ...(plain.gcode !== made.gcode ? { machine: plain.gcode } : {}), ...(file !== made.gcode ? { file } : {}), fileLog,
    fileName, exts: PE.postExtensions(), ...(parts ? { parts } : {}),
  };
}

const at = process.argv.indexOf("--case");
if (at >= 0) {
  const c = CASES[Number(process.argv[at + 1])];
  process.stdout.write("\u0001" + JSON.stringify(await runCase(c)));
} else {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: ${res.gcode ? res.gcode.split("\n").length + " lines" : "no G-code (" + res.none + ")"}, ${res.warnings.length} warnings, ${res.notes.length} notes`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/gcode-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
