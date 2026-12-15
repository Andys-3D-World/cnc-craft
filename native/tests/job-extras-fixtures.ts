// REFERENCE OF THE JOB TAB EXTRAS for the twin test of the native trial app: cost calculator (native/src/costwin.rs),
// export of the drawing (native/src/exportwin.rs) and the setup sheet (native/src/sheetwin.rs).
// The windows live in src-ui (costctl.rs, exportw.rs, sheeth.rs – WebAssembly); here they run headless in node from the
// app's own built module src/uiGen/cnc_ui_bg.wasm (npm run build:ui) with the same hosts as src/ui/costCalc.ts,
// src/ui/exportMenu.ts and src/ui/setupSheetDialog.ts:
//  - cost: cost_parts, cost_guess, cost_window_init, cost_read, cost_result_of of the app, the time from generateGcodeFull
//    (flat, preview) + parseGcodeProgram + motionLimits as cost_open does, calcCost; the CSV file as save_csv writes it
//  - export: export_drawing of the app with a fake save dialog and writeFile (the written text is recorded). Without Tauri
//    the app writes with vectorExport.ts (the Rust vector_export is the same code the trial app mounts)
//  - setup sheet: setup_sheet_open of the app; the sheet data is taken where the app turns it into the page (the
//    JSON.stringify for sheet_html), before the window opens. Time zone UTC and a fixed clock, so the date is the same each run
//
// Make the fixtures (after `node scripts/buildWasm.mjs` and `npm run build:ui`):
//   node native/tests/job-extras-fixtures.ts
// writes native/tests/fixtures/job-extras-twins.json; `cd native && cargo test --release extras` compares.
// Each case runs in its own node process (app modules read their settings once, when they are loaded).
import { readFileSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface XCase extends Case {
  /** cost window inputs (field id → text) as typed; tiersOn; area "sheet" */
  costVals?: Record<string, string>[];
  /** a loaded G-code file (setup sheet from a file) */
  file?: { label: string; text: string };
  /** selected shapes (indices) for the export */
  sel?: number[];
  /** big part split into pieces (assembly page): "stale" keeps the stored fingerprint, "fresh" stores the right one */
  split?: "stale" | "fresh";
}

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
const arc = (id: string, x: number, y: number, w: number, h: number, mx: number, my: number, mode: string) =>
  ({ id, type: "arc", x: x * P, y: y * P, w: w * P, h: h * P, midX: mx * P, midY: my * P, rotation: 0, millingMode: mode, millingDepth: -1 });
const project = (mode: string, shapes: unknown[], extra: Record<string, unknown> = {}) =>
  ({ format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes, machineMode: mode, ...extra });

const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, length: 22 },
  { id: "a2", name: "Flat 2 mm", type: "endmill", diameter: 2, shankDia: 3.175, flutes: 2, stepZ: 0.5, feedrate: 600, rpm: 20000, plungeFeed: 200 },
  { id: "v1", name: "V 90°", type: "vbit", diameter: 6, angle: 90, tipDia: 0.1, flutes: 1, stepZ: 1, feedrate: 800, rpm: 18000 },
]);
const layers = JSON.stringify([
  { id: "L1", name: "Schneiden", color: "#ff4040", mode: "line", power: 80, speed: 400, passes: 2, air: true, material: "Pappel-Sperrholz", thickness: 4 },
  { id: "L2", name: "Gravur", color: "#40a0ff", mode: "fill", power: 30, speed: 3000, passes: 1, material: "", thickness: 0 },
]);
const costStored = JSON.stringify({
  machineRate: 4.5, matPrice: 22, matArea: "parts", waste: 10, setupMin: 12, pieceMin: 3, laborRate: 32.5, extra: 1.2, qty: 5, markup: 40,
  currency: "CHF", prices: [{ name: "Pappel-Sperrholz 4 mm", price: 18.5 }, { name: "MDF 6 mm", price: 9 }, { name: "Alu", price: 120 }],
  matName: "MDF 6 mm", tiersOn: true, tiers: [{ qty: 10, markup: 30 }, { qty: 50, markup: 20 }, { qty: 0, markup: 0 }],
});

const millShapes = [
  poly("o1", rectPts(20, 20, 140, 90), true, "outside", { millingDepth: -6, toolId: "a1", ops: [{ kind: "chamfer", toolId: "v1", depth: -1, chamferW: 1 }] }),
  circle("p1", 60, 55, 15, "pocket", { millingDepth: -3, toolId: "a2" }),
  circle("d1", 110, 40, 2, "drill", { millingDepth: -6 }),
  poly("l1", [pt(30, 80), pt(130, 80)], false, "on-line", { millingDepth: -1, toolId: "v1", groupId: "g1" }),
  arc("a1", 90, 60, 30, 0, 105, 72, "on-line"),
  poly("z1", rectPts(0, 0, 15, 10), true, "outside", { keepOut: { height: 18, margin: 4 } }),
];
const laserShapes = [
  poly("q1", rectPts(10, 10, 110, 70), true, "outside", { laserLayerId: "L1" }),
  poly("q2", rectPts(30, 30, 80, 50), true, "fill", { laserLayerId: "L2" }),
  circle("q3", 95, 25, 6, "outside", { laserLayerId: "L1", groupId: 7 }),
  { id: "t1", type: "text", text: "Hi", x: 40, y: 120, w: 30, h: 16, fontSize: 12, rotation: 0, millingMode: "on-line", laserLayerId: "L2" },
];
const plasmaShapes = [poly("r1", rectPts(10, 10, 160, 110), true, "outside"), circle("r2", 60, 60, 12, "inside"), arc("r3", 100, 30, 40, 20, 125, 32, "on-line")];

const sheetVals = { "co-mrate": "2,5", "co-mprice": "40", "co-area": "sheet", "co-waste": "", "co-setup": "5", "co-piece": "x", "co-lrate": "25",
  "co-extra": "3.75", "co-qty": "12.4", "co-markup": "25", "co-cur": "  US-Dollar ", "co-tq0": "10", "co-tm0": "15", "co-tq1": "", "co-tm1": "", "co-tq2": "100", "co-tm2": "5", "co-mat": "", "co-tiers": true } as Record<string, any>;
const plainVals = { "co-mrate": "3", "co-mprice": "15", "co-area": "parts", "co-waste": "15", "co-setup": "10", "co-piece": "5", "co-lrate": "20",
  "co-extra": "0", "co-qty": "1", "co-markup": "30", "co-cur": "€", "co-tq0": "10", "co-tm0": "25", "co-tq1": "50", "co-tm1": "20", "co-tq2": "100", "co-tm2": "15", "co-mat": "", "co-tiers": false } as Record<string, any>;

const fileText = ["(part.nc)", "G21", "G90", "M3 S12000", "G0 Z5", "G0 X10 Y10", "G1 Z-1.5 F300", "G1 X60 Y10 F900", "G1 X60 Y40", "G1 X10 Y40", "G1 X10 Y10",
  "G0 Z5", "M5", "M30"].join("\n");

const CASES: XCase[] = [
  { name: "mill-de", lang: "de", settings: { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" }, project: project("mill", millShapes),
    costVals: [plainVals, sheetVals], sel: [0, 3] },
  { name: "mill-stock-it", lang: "it", settings: { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a2", cnc_craft_cost: costStored,
    cnc_craft_stock_mill: JSON.stringify({ w: 250, h: 120, thick: 8 }) }, project: project("mill", millShapes.slice(0, 3)), costVals: [sheetVals] },
  { name: "laser-en", lang: "en", settings: { cnc_craft_laser_layers: layers, cnc_craft_active_laser_layer: "L2", cnc_craft_cost: costStored },
    project: project("laser", laserShapes), costVals: [plainVals] },
  { name: "laser-pl", lang: "pl", settings: { cnc_craft_laser_layers: layers }, project: project("laser", laserShapes.slice(1)), costVals: [sheetVals] },
  { name: "plasma-fr", lang: "fr", settings: {}, project: project("plasma", plasmaShapes), costVals: [plainVals, sheetVals], sel: [2] },
  { name: "mill-es", lang: "es", settings: {}, project: project("mill", [poly("b1", rectPts(5, 5, 290, 190), true, "outside", { millingDepth: -12 })]), costVals: [sheetVals] },
  { name: "file-nl", lang: "nl", settings: {}, project: project("mill", millShapes.slice(0, 2)), file: { label: "part.nc", text: fileText } },
];

// two-sided milling (one sheet for both sides) and the assembly page of a split part
const twoTools = JSON.stringify([...JSON.parse(tools), { id: "pin3", name: "Pin 3 mm", type: "endmill", diameter: 3, shankDia: 3, flutes: 2, stepZ: 1, feedrate: 500, rpm: 18000, plungeFeed: 150 }]);
const twoBeds = (n: number, two: Record<string, unknown>) => ({ beds: [{ name: "", done: false, n, mode: "mill", twoSided: two }], activeBed: 0 });
const seam = { axis: "x", pos: 200, joint: "puzzle", size: 20, depth: 12, count: 2, spacing: 100, clearance: 0.15, alternate: false };
const longPart = [
  poly("L1", rectPts(10, 20, 390, 150), true, "outside", { millingDepth: -6 }),
  circle("L2", 100, 85, 15, "pocket", { millingDepth: -3 }),
  circle("L3", 300, 85, 3, "drill", { millingDepth: -6 }),
];
CASES.push(
  { name: "two-sided-pins-en", lang: "en", settings: { cnc_craft_tool_library: twoTools, cnc_craft_active_tool_id: "a1" }, project: project("mill", [
    poly("f1", rectPts(40, 40, 120, 100), true, "pocket", { millingDepth: -10 }), circle("f2", 160, 70, 15, "outside", { millingDepth: -12, skinH: 0.6 }),
    poly("f3", rectPts(0, 0, 12, 10), true, "outside", { keepOut: { height: 20, margin: 3 } }),
    poly("b1", rectPts(40, 40, 120, 100), true, "pocket", { millingDepth: -10, side: "back", toolId: "a2" }), circle("b2", 160, 70, 15, "outside", { millingDepth: -12, side: "back" })],
    twoBeds(5, { on: true, flip: "lr", stock: { x: 20, y: 20, w: 200, h: 120 }, thickness: 18, pinsOn: true, pinDia: 6, pinDepth: 4, pins: [{ x: 120, y: 25 }, { x: 120.25, y: 135 }], pinsAuto: false, pinToolId: "pin3" })) },
  { name: "two-sided-top-de", lang: "de", settings: { cnc_craft_tool_library: twoTools, cnc_craft_active_tool_id: "a2" }, project: project("mill", [
    circle("f4", 100, 80, 20, "outside", { millingDepth: -6 }), circle("b4", 100, 80, 10, "pocket", { millingDepth: -15, side: "back" })],
    twoBeds(2, { on: true, flip: "fb", zRef: "top", stock: { x: 50, y: 30, w: 100, h: 100 }, thickness: 20.5, pinsOn: false })) },
  { name: "two-sided-empty-back-it", lang: "it", settings: { cnc_craft_tool_library: twoTools, cnc_craft_active_tool_id: "a1" }, project: project("mill", [
    poly("f5", rectPts(30, 30, 90, 70), true, "outside", { millingDepth: -5 })],
    twoBeds(1, { on: true, flip: "lr", stock: { x: 10, y: 10, w: 120, h: 90 }, thickness: 12, pinsOn: true, pinDia: 8, pinDepth: 5, pins: [{ x: 70, y: 15 }], pinsAuto: false })) },
  { name: "split-stale-en", lang: "en", settings: { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" }, split: "stale",
    project: project("mill", longPart, { beds: [{ name: "Long", done: false, n: 3, mode: "mill", split: { id: "sp1", seams: [seam], made: "old" } }], activeBed: 0 }) },
  { name: "split-fresh-pl", lang: "pl", settings: { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" }, split: "fresh",
    project: project("mill", longPart, { beds: [{ name: "Long", done: false, n: 3, mode: "mill", split: { id: "sp1", seams: [seam, { ...seam, axis: "y", pos: 90, joint: "finger" }], made: "x" } }], activeBed: 0 }) },
  { name: "split-piece-fr", lang: "fr", settings: { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" }, split: "stale",
    project: project("mill", [...longPart, poly("A1", rectPts(5, 5, 200, 140), true, "outside", { millingDepth: -6 })], { beds: [
      { name: "Long", done: false, n: 3, mode: "mill", split: { id: "sp1", seams: [seam], made: "old" } },
      { name: "Long A1", done: false, n: 1, mode: "mill", piece: { of: "sp1", name: "A1" } }], activeBed: 1 }) },
);

const NOW = Date.UTC(2026, 0, 5, 8, 4, 9);

/** the project as the case ran it (the right fingerprint stored for "fresh") */
const data0 = (c: XCase) => JSON.parse(JSON.stringify(c.project));

async function runCase(c: XCase) {
  const { shapes, mode, i18n, cam, TL } = await setupCase(c);
  const ui: any = await import("../../src/uiGen/cnc_ui.js");
  ui.initSync({ module: readFileSync(new URL("../../src/uiGen/cnc_ui_bg.wasm", import.meta.url)) });
  // web_sys::window() checks `instanceof Window`: the global object is the window here (the stored settings are read
  // from window.localStorage, which setupCase fills)
  (globalThis as any).Window = class { static [Symbol.hasInstance](x: unknown) { return x === globalThis; } };
  ui.set_text_format?.((key: string, vars: string) => i18n.t(key, JSON.parse(vars)));
  const { parseGcodeProgram, MOVE_CUT } = await import("../../src/sim/gcodeParser.ts");
  const { motionLimits } = await import("../../src/sim/motionLimits.ts");
  const { groupBounds, MM_TO_PIXEL, arcGeometry, shapeToPaths } = await import("../../src/shapeTransform.ts");
  const LL = await import("../../src/laserLayers.ts");
  const MM = await import("../../src/machineMode.ts");
  const { getStock } = await import("../../src/stock.ts");
  const { calcCost } = await import("../../src/costCore.ts");
  const out: any = { lang: i18n.currentLanguage() };

  // ------------------------------------------------------------ cost (cost_open)
  const costHost = { t: i18n.t, keysWithPrefix: i18n.keysWithPrefix, currentLanguage: i18n.currentLanguage, groupBounds, MM: MM_TO_PIXEL, isLaser: MM.isLaser,
    layersUsedBy: LL.layersUsedBy, calcCost };
  if (c.costVals) {
    const res = await cam.generateGcodeFull(shapes, { flat: true, preview: true } as any);
    const timeS = res.gcode ? parseGcodeProgram(res.gcode.split("\n"), { motion: motionLimits() }).totalTime : null;
    const parts = ui.cost_parts(costHost, shapes);
    const guess = ui.cost_guess(costHost, shapes);
    const init = ui.cost_window_init(guess);
    const st = getStock();
    const sheetM2 = st.w * st.h / 1e6;
    const lang = i18n.currentLanguage();
    const comma = (1.5).toLocaleString(lang).includes(",");
    const csvOf = (rows: any[]) => {
      const cell = (v: any) => {
        let s = typeof v === "number" ? (comma ? String(v).replace(".", ",") : String(v)) : String(v);
        return /[";,\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
      };
      const lines = [[i18n.t("cost.csvItem"), i18n.t("cost.csvValue"), i18n.t("cost.csvUnit")].map(cell).join(comma ? ";" : ",")];
      for (const r of rows) lines.push(r.map(cell).join(comma ? ";" : ","));
      return "﻿" + lines.join("\r\n") + "\r\n";
    };
    const runs = c.costVals.map(vals => {
      const o = ui.cost_read(vals, vals["co-tiers"] === true, init.prices);
      const area = o.matArea === "sheet" ? sheetM2 : parts;
      const r = calcCost(timeS ?? 0, area, o);
      const result = ui.cost_result_of(costHost, r, o);
      return { vals, o, area, r, result, csv: csvOf(result.csvRows) };
    });
    out.cost = { timeS, none: res.gcode ? null : res.none, parts, guess, init, stock: { w: st.w, h: st.h, thick: st.thick }, runs };
  }

  // ------------------------------------------------------------ export (export_drawing)
  if (!c.file) {
    const { toSvg, toDxf, toPdf, toHpgl, curveItems } = await import("../../src/vectorExport.ts");
    const { modeColor } = await import("../../src/render.ts");
    const WR: any = { svg: toSvg, dxf: toDxf, pdf: toPdf, plt: toHpgl };
    const sel = (c.sel ?? []).map(i => shapes[i]);
    let written: { path: string; text: string } | null = null;
    const logs: string[] = [];
    const expHost = (format: string) => ({
      t: i18n.t, K: MM_TO_PIXEL, app: () => ({ shapes }), selectedShapes: () => sel, isLaser: () => MM.isLaser(), isPlasma: () => MM.isPlasma(),
      layerForShape: (s: any) => LL.layerForShape(s), modeColor: (m: string | undefined) => modeColor(m), arcGeometry: (s: any) => arcGeometry(s),
      shapeToPaths: (s: any) => shapeToPaths(s), curveItems: (l: any[]) => curveItems(l), names: { svg: "SVG", dxf: "DXF", pdf: "PDF", plt: "PLT / HPGL" },
      save: async (o: any) => { logs.push(`dialog ${o.title} ${o.defaultPath}`); return "/out/cnc-craft." + format; },
      write: async (f: string, _raw: any[], items: any[]) => WR[f](items),
      writeFile: async (p: string, text: string) => { written = { path: p, text }; },
    });
    const files: any = {};
    for (const all of [false, true]) for (const f of ["svg", "dxf", "pdf", "plt"]) {
      if (all && !sel.length) continue;
      written = null; logs.length = 0;
      await ui.export_drawing(expHost(f), f, all, (s: string) => logs.push(s));
      files[(all || !sel.length ? "all" : "sel") + "." + f] = { text: (written as any)?.text ?? null, log: [...logs] };
    }
    out.export = { items: ui.export_shape_items(expHost("svg"), shapes), selItems: sel.length ? ui.export_shape_items(expHost("svg"), sel) : null, files };
  }

  // ------------------------------------------------------------ setup sheet (setup_sheet_open)
  {
    const g = globalThis as any;
    const { rustOnly } = await import("../../src/wasm/rustNow.ts");
    const TL = await import("../../src/toolLibrary.ts");
    const { slotNumber } = await import("../../src/magazineStore.ts");
    const { cutForShape } = await import("../../src/plasmaCuts.ts");
    const { isKeepOut, keepValues } = await import("../../src/keepOut.ts");
    const { zonesFromShapes } = await import("../../src/keepOutShapes.ts");
    const { summarizeJob, zeroPosition } = await import("../../src/setupSheet.ts");
    const TS = await import("../../src/twoSidedJob.ts");
    const { skinInfo } = await import("../../src/skinNotes.ts");
    const B: any = await import("../../src/editor/beds.ts");
    const { flipLine, mirrorPoint } = await import("../../src/twoSided.ts");
    const { computeSplit, splitOfBed } = await import("../../src/splitJob.ts");
    const { fmtLenU } = await import("../../src/units.ts");
    const state = { shapes };
    // big part split into pieces: splitOfBed / bedPiece as src-ui/splitjob.rs and bedst.rs give them (the beds window does
    // not run here), computeSplit as splitDrawing with the options of src-ui/splitjob.rs (like seam-fixtures.ts)
    const S = await import("../../src/seamSplit.ts");
    const { bedSizeMm } = await import("../../src/editor/editorState.ts");
    const proj: any = c.project;
    const beds: any[] | null = Array.isArray(proj.beds) ? proj.beds : null;
    const act = proj.activeBed ?? 0;
    const radiusOf = (v: any) => {
      const tl: any = TL.getTool(v.toolId) || TL.activeTool || TL.getTools()[0];
      if (!tl) return 1.5;
      const r = TL.cutDiameter(tl) / 2;
      const angle = Number(tl.angle);
      if (v.mode === "on-line" && TL.CONE_TYPES.includes(tl.type) && angle > 0 && angle < 180)
        return Math.min(r, (tl.tipDia ? Number(tl.tipDia) : 0) / 2 + Math.abs(Number(v.depth)) * Math.tan(angle / 2 * Math.PI / 180));
      return r;
    };
    const splitOpts = () => ({ bed: bedSizeMm(), radiusOf, fallbackDepth: -2 });
    const toolInfo = () => TL.getTools().map((t: any) => `${t.id}:${TL.cutDiameter(t)}`).join(",") + "|" + (TL.activeTool?.id ?? "");
    const bedList = (i: number) => {
      const start = beds!.slice(0, i).reduce((n: number, b: any) => n + b.n, 0);
      return i === act ? shapes : JSON.parse(JSON.stringify(proj.shapes.slice(start, start + beds![i].n)));
    };
    const fp = (list: any[], setup: any) => S.splitFingerprint(list, setup, toolInfo());
    if (c.split === "fresh" && beds) {
      const i = beds.findIndex(b => b.split);
      beds[i].split.made = fp(bedList(i), S.cleanSplit(beds[i].split));
    }
    const splitOfBedFix = () => {
      if (!c.split || !beds) return null;
      const own = beds[act].split ? S.cleanSplit(beds[act].split) : null;
      if (own && own.seams.length) return { setup: own, shapes, piece: null, stale: own.made ? own.made !== fp(shapes, own) : false };
      const pc = beds[act].piece;
      const src = pc ? beds.findIndex(b => b.split && b.split.id === pc.of) : -1;
      if (src < 0) return null;
      const setup = S.cleanSplit(beds[src].split);
      const list = bedList(src);
      return { setup, shapes: list, piece: pc.name, stale: setup.made !== fp(list, setup) };
    };
    const splitHost = c.split ? { splitOfBed: splitOfBedFix, computeSplit: (list: any[], setup: any) => S.splitDrawing(list, setup, splitOpts() as any),
      issueText: (i: any, kind: string) => `issue ${i.code} ${kind}`, bedPiece: () => beds?.[act]?.piece ?? null } : {};
    const streamState = c.file ? { loadedLines: c.file.text.split("\n"), label: c.file.label } : { loadedLines: [], label: "" };
    const host = {
      t: i18n.t, currentLanguage: i18n.currentLanguage, keysWithPrefix: i18n.keysWithPrefix, state, streamState, generateGcodeFull: cam.generateGcodeFull,
      machine: { connected: false, wcs: null }, getMachineMode: MM.getMachineMode, getStock, parseGcodeProgram, MOVE_CUT, motionLimits,
      getTool: TL.getTool, toolForShape: TL.toolForShape, toolNumber: TL.toolNumber, slotNumber,
      extraOps: (s: any): any[] => rustOnly("mill_ops", { ops: s?.ops ?? null }, "mill ops"), layersUsedBy: LL.layersUsedBy, cutForShape, isKeepOut, keepValues,
      zonesFromShapes, limitReport: () => [], summarizeJob, zeroPosition, activeSetup: TS.activeSetup, depthWarnings: TS.depthWarnings, pinTool: TS.pinTool,
      pinWarnings: TS.pinWarnings, skinInfo, sideShapes: B.sideShapes, bedPiece: B.bedPiece, flipLine, mirrorPoint, computeSplit, splitOfBed,
      issueText: () => "", fmtLenU, readInRust: async (_c: string, _a: any, ts: () => any) => ts(), save: async () => null, writeFile: async () => {},
      ...splitHost,
    };
    // no window for the sheet (it would mount the page into the fake document): data only
    delete (globalThis as any).Window;
    // the data goes to sheet_html as JSON: take it there (the window itself needs a browser)
    let data: any = null;
    const stringify = JSON.stringify;
    JSON.stringify = function (v: any, ...rest: any[]) {
      if (v && typeof v === "object" && "svg" in v && "zeroZ" in v && !data) data = JSON.parse(stringify(v));
      return (stringify as any).call(JSON, v, ...rest);
    } as any;
    const logs: string[] = [];
    try { await ui.setup_sheet_open(host, (m: string) => logs.push(m)); } catch { /* no window in node */ }
    JSON.stringify = stringify;
    out.sheet = { data, log: logs };
    if (c.split === "fresh") out.project = data0(c);
    void g;
  }
  return out;
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (at >= 0) {
  const c = CASES[Number(process.argv[at + 1])];
  let seed = 7;
  Math.random = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
  const RealDate = Date;
  (globalThis as any).Date = class extends RealDate {
    constructor(...a: any[]) { if (a.length) super(...(a as [])); else super(NOW); }
    static now() { return NOW; }
  };
  process.stdout.write("\u0001" + JSON.stringify(await runCase(c)));
} else if (main) {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28, env: { ...process.env, TZ: "UTC" } });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: cost ${res.cost ? res.cost.runs.length + " runs, " + Math.round(res.cost.timeS ?? -1) + " s" : "-"}, export ${res.export ? Object.keys(res.export.files).length + " files" : "-"}, sheet ${res.sheet.data ? "yes" : "no: " + res.sheet.log.join(" ")}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/job-extras-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
