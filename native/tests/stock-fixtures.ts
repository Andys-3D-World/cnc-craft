// REFERENCE OF THE MATERIAL PLATE (stock) for the twin test of the native trial app (native/src/stockplate.rs).
// The panel lives in src-ui/stockw.rs (Leptos, needs the browser) and calls src/stock.ts through its host. Here each case
// opens a small project like gcode-fixtures.ts (setupCase), then runs the same stock.ts functions the panel buttons call
// (setStockPose, newOwnPlate, newPlate, resetPlate, markFromGcode, undoLastMark, plateSnapshot/loadPlateSnapshot, the
// options + saveStockOptions) and records the stored text after each step, the result and usedPercent. At the end the
// G-code of the project (generateGcodeFull, without post-processor) shows what the plate does to it.
// The clock is fixed (Date.prototype.toISOString), so the job dates are the same each run.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/stock-fixtures.ts
// writes native/tests/fixtures/stock-twins.json; `cd native && cargo test --release stockplate` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

type Step = { op: string; p?: Record<string, unknown>; w?: number; h?: number; text?: string; label?: string; width?: number; upTo?: number; o?: Record<string, unknown> };
interface StockCase extends Case { mode: string; steps: Step[] }

const DATE = "2026-03-04T05:06:07.089Z";
const P = 2;
const pt = (x: number, y: number) => ({ x: x * P, y: y * P });
const rectPts = (x0: number, y0: number, x1: number, y1: number) => [pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)];
const poly = (id: string, pts: { x: number; y: number }[], closed: boolean, mode: string, extra: Record<string, unknown> = {}) => {
  const xs = pts.map(p => p.x), ys = pts.map(p => p.y);
  const x = Math.min(...xs), y = Math.min(...ys);
  return { id, type: "polyline", points: pts, closed, x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y, rotation: 0, millingMode: mode, millingDepth: -2, ...extra };
};
const project = (mode: string, shapes: unknown[], extra: Record<string, unknown> = {}) =>
  ({ format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes, machineMode: mode, ...extra });
const square = (x0: number, y0: number, x1: number, y1: number) =>
  `G0 X${x0} Y${y0}\nG1 Z-1 F300\nG1 X${x1} Y${y0} F800\nG1 X${x1} Y${y1}\nG1 X${x0} Y${y1}\nG1 X${x0} Y${y0}\nG0 Z5`;

const CASES: StockCase[] = [
  {
    name: "stock-mill-steps", lang: "en", mode: "mill", settings: {},
    project: project("mill", [poly("a", rectPts(20, 20, 60, 50), true, "outside", { millingDepth: -12 }), poly("b", rectPts(150, 30, 190, 70), true, "outside")]),
    steps: [
      { op: "pose", p: { thick: 10 } },
      { op: "newOwn", w: 250, h: 150 },
      { op: "pose", p: { x: 5, y: -2.5 } },
      { op: "mark", text: square(10, 10, 70, 60), label: "drawing", width: 6 },
      { op: "mark", text: square(100, 20, 130, 40), label: "job", width: 3 },
      { op: "mark", text: square(140, 10, 200, 90), label: "stopped", width: 3, upTo: 4 },
      { op: "undo" },
      { op: "opts", o: { margin: 1.5, skipUsed: true } },
      { op: "snap" },
      { op: "pose", p: { thick: 2000, x: 30000 } },
    ],
  },
  {
    name: "stock-laser-new-reset", lang: "de", mode: "laser", settings: {},
    project: project("laser", [poly("a", rectPts(20, 20, 60, 50), true, "outside"), poly("b", rectPts(100, 100, 140, 150), true, "outside")]),
    steps: [
      { op: "mark", text: "G0 X20 Y20\nM4 S800\nG1 X60 Y20 F1000\nG1 X60 Y50\nG1 X20 Y50\nG1 X20 Y20\nM5", label: "drawing", width: 0.3 },
      { op: "snap" },
      { op: "new" },
      { op: "undo" },
      { op: "loadSnap", label: "rest" },
      { op: "opts", o: { skipUsed: false, margin: 0 } },
      { op: "reset" },
      { op: "loadSnap", label: "rest" },
    ],
  },
];

async function runCase(c: StockCase) {
  Date.prototype.toISOString = () => DATE;
  const { store } = await setupCase(c);
  const ST = await import("../../src/stock.ts");
  const MM = await import("../../src/machineMode.ts");
  const key = "cnc_craft_stock_" + c.mode;
  let snap: any = null;
  const out = [];
  for (const s of c.steps) {
    let ret: unknown = null;
    switch (s.op) {
      case "pose": ST.setStockPose(s.p as any); break;
      case "newOwn": ST.newOwnPlate(s.w!, s.h!); break;
      case "new": ST.newPlate(); break;
      case "reset": ST.resetPlate(); break;
      case "undo": ret = ST.undoLastMark(); break;
      case "mark": ret = await ST.markFromGcode(s.text!.split("\n"), s.label!, s.width!, s.upTo ?? Infinity, MM.getMachineMode()); break;
      case "snap": snap = ST.plateSnapshot(); break;
      case "loadSnap": ret = ST.loadPlateSnapshot(snap, s.label!); break;
      case "opts": Object.assign(ST.stockOptions, s.o); ST.saveStockOptions(); break;
    }
    out.push({ ...s, after: { plate: store.get(key) ?? null, options: store.get("cnc_craft_stock_options") ?? null, ret: typeof ret === "boolean" || typeof ret === "number" ? ret : null, percent: ST.usedPercent() } });
  }
  const cam = await import("../../src/cam.ts");
  const { state } = await import("../../src/main.ts") as any;
  const made = await cam.generateGcodeFull(state.shapes);
  return { steps: out, date: DATE, bed: [300, 200], gcode: { gcode: made.gcode, warnings: made.warnings } };
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (!main) { /* imported */ } else if (at >= 0) {
  const c = CASES[Number(process.argv[at + 1])];
  process.stdout.write("\u0001" + JSON.stringify(await runCase(c)));
} else {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: ${res.steps.length} steps, G-code ${res.gcode.gcode ? res.gcode.gcode.split("\n").length + " lines" : "none"}, ${res.gcode.warnings.length} warnings`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/stock-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
