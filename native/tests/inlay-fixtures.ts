// REFERENCE OF THE INLAY for the twin test of the native trial app (native/src/inlay.rs).
// The dialog lives in src-ui/fixw.rs (inlay_open, Leptos); the calculation is the app's own rules.rs inlayParts (Rust as
// WebAssembly, called through ruleNow like the dialog's inlayRust). The OK handler of the dialog is written out below
// (same field rules, same writing back), then the G-code (generateGcodeFull) and the shapes are recorded. New ids are
// random in the app: fixed ones are given here and in the test.
//
//   node native/tests/inlay-fixtures.ts   → native/tests/fixtures/inlay-twins.json; `cd native && cargo test --release inlay`
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface InlayCase extends Case { sel: string[]; depth: string; gap: string; newIds: string[] }
const P = 2;
const pt = (x: number, y: number) => ({ x: x * P, y: y * P });
const poly = (id: string, pts: { x: number; y: number }[], closed: boolean, mode: string, extra: Record<string, unknown> = {}) => {
  const xs = pts.map(p => p.x), ys = pts.map(p => p.y);
  const x = Math.min(...xs), y = Math.min(...ys);
  return { id, type: "polyline", points: pts, closed, x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y, rotation: 0, millingMode: mode, millingDepth: -2, ...extra };
};
const circle = (id: string, cx: number, cy: number, r: number, mode: string, extra: Record<string, unknown> = {}) =>
  ({ id, type: "circle", x: cx * P, y: cy * P, w: r * P, h: r * P, rotation: 0, millingMode: mode, millingDepth: -2, ...extra });
const project = (shapes: unknown[]) => ({ format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes, machineMode: "mill" });
const TOOLS = [
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400 },
  { id: "v1", name: "V 60°", type: "vbit", diameter: 6, angle: 60, tipDia: 0.1, flutes: 1, stepZ: 1, feedrate: 800, rpm: 18000 },
];
const settings = { cnc_craft_tool_library: JSON.stringify(TOOLS), cnc_craft_active_tool_id: "v1" };
const heart = [pt(40, 30), pt(55, 45), pt(60, 60), pt(50, 68), pt(40, 60), pt(30, 68), pt(20, 60), pt(25, 45)];

const CASES: InlayCase[] = [
  { name: "inlay-heart-circle", lang: "en", settings, sel: ["h1", "c1", "l1"], depth: "3", gap: "0.5", newIds: ["p1", "p2"],
    project: project([poly("h1", heart, true, "outside", { groupId: "g1", vStart: 2 }), circle("c1", 80, 50, 8, "inside"), poly("l1", [pt(10, 10), pt(50, 12)], false, "on-line")]) },
  { name: "inlay-defaults", lang: "de", settings, sel: ["r1"], depth: "", gap: "-2", newIds: ["p1"],
    project: project([poly("r1", [pt(20, 20), pt(70, 20), pt(70, 50), pt(20, 50)], true, "pocket", { tabs: 2, parentChainId: "x" })]) },
];

async function runCase(c: InlayCase) {
  const { shapes, cam } = await setupCase(c);
  const { ruleNow } = await import("../../src/ruleCheckRust.ts");
  const { isClosedShape, cloneShape } = await import("../../src/shapeTransform.ts");
  const { t } = await import("../../src/i18n/i18n.ts");
  const MAIN = await import("../../src/main.ts") as any;
  const state: any = { shapes, selectedShapeIds: c.sel };
  const ids = new Set(c.sel);
  const sel = state.shapes.filter((s: any) => ids.has(s.id) && isClosedShape(s) && (s.type === "polyline" || s.type === "circle"));
  const pf = (s: string, d: number) => parseFloat(s) || d;
  const depth = Math.max(0.5, pf(c.depth, 3)), gap = Math.max(0, pf(c.gap, 0));
  const start = Math.max(0, depth - gap);
  const r: any = ruleNow(["inlayParts", cloneShape(sel), { depth, gap }, c.newIds.slice(0, sel.length)], null, () => true);
  let log = null;
  if (r) {
    sel.forEach((s: any, i: number) => { s.millingMode = r.sel[i]?.millingMode; s.millingDepth = r.sel[i]?.millingDepth; delete s.vStart; });
    state.shapes = [...state.shapes, ...r.plugs];
    state.selectedShapeIds = r.plugs.map((p: any) => p.id);
    log = t("inlay.done", { n: sel.length, p: depth.toFixed(1), s: start.toFixed(1) });
  }
  MAIN.state.shapes = state.shapes;
  const made = await cam.generateGcodeFull(state.shapes);
  return { after: JSON.parse(JSON.stringify(state.shapes)), selected: state.selectedShapeIds, log, gcode: made.gcode };
}

const at = process.argv.indexOf("--case");
if (at >= 0) {
  process.stdout.write("\u0001" + JSON.stringify(await runCase(CASES[Number(process.argv[at + 1])])));
} else {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: ${res.gcode ? res.gcode.split("\n").length + " lines" : "no G-code"}, ${res.log}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/inlay-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
