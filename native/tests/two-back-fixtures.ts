// REFERENCE OF THE APP for the back view of two-sided milling in the native trial app (native/src/twowin.rs, project.rs
// show_side). Runs the app's own code in node with the WebAssembly core: the window shows the BACK (viewSide "back",
// as after the "Back" button in src-ui/bedst.rs show_side: the back shapes are on screen, the front is the hidden list).
// Recorded: the G-code "To machine" builds for the back (generateGcodeFull, cam.ts → twoSidedJob with side "back"),
// "cut through" on the back (setThroughDepth with side "back") and the status line (refresh in twoh.rs, written out).
// The beds are the stand-in of gcode-fixtures.ts (setupCase); only the view is switched here.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/two-back-fixtures.ts
// writes native/tests/fixtures/two-back-twins.json; `cd native && cargo test --release two_back` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface BackCase extends Case { through: string[] }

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
const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400 },
  { id: "a2", name: "Flat 2 mm", type: "endmill", diameter: 2, shankDia: 3.175, flutes: 2, stepZ: 0.5, feedrate: 600, rpm: 20000, plungeFeed: 200, wearOffset: 0.1 },
]);
const st = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" };
const proj = (shapes: any[], two: unknown, w = 300, h = 200) => ({
  format: "cnc-craft-project", version: 1, bed: { w, h }, shapes, machineMode: "mill",
  beds: [{ name: "", done: false, n: shapes.length, mode: "mill", twoSided: two }], activeBed: 0,
});
const front = [poly("f1", rectPts(40, 40, 120, 100), true, "pocket", { millingDepth: -10 }), circle("f2", 160, 70, 15, "outside", { millingDepth: -12, skinH: 0.6 })];
const backs = [poly("b1", rectPts(100, 40, 180, 100), true, "pocket", { millingDepth: -10, side: "back" }), circle("b2", 60, 70, 15, "outside", { millingDepth: -12, side: "back" }),
  poly("b3", rectPts(70, 120, 100, 140), true, "outside", { millingDepth: -6, side: "back", groupId: "g1" }), circle("b4", 85, 130, 4, "inside", { millingDepth: -3, side: "back", groupId: "g1" })];
const setLr = { on: true, flip: "lr", stock: { x: 20, y: 20, w: 200, h: 140 }, thickness: 18, zRef: "spoil", pinsOn: true, pinDia: 6, pinDepth: 4, pins: [{ x: 120, y: 25 }, { x: 120, y: 155 }], pinsAuto: false, pinToolId: "a2" };
const setFb = { on: true, flip: "fb", zRef: "top", stock: { x: 30, y: 30, w: 180, h: 130 }, thickness: 20, pinsOn: false, pinDia: 8, pinDepth: 10, pins: [], pinsAuto: true };
const CASES: BackCase[] = [
  { name: "back-lr-spoil-en", lang: "en", settings: st, project: proj([...front, ...backs], setLr), through: ["b1", "b2"] },
  { name: "back-fb-top-de", lang: "de", settings: st, project: proj([...front, ...backs], setFb), through: ["b3"] },
  { name: "back-only-fr", lang: "fr", settings: st, project: proj(backs.slice(0, 2), setLr), through: ["b2"] },
  { name: "back-empty-it", lang: "it", settings: st, project: proj(front, setFb), through: [] },
];

async function runCase(cs: BackCase) {
  // setupCase takes "side" off the back shapes in place: keep the project as saved
  const saved = JSON.parse(JSON.stringify(cs.project));
  const { i18n, cam } = await setupCase(cs);
  const t = i18n.t;
  const BF = (await import("../../src/editor/beds.ts") as any).__bedFix;
  const SH = await import("../../src/shapeTransform.ts") as any;
  const TJ = await import("../../src/twoSidedJob.ts");
  const U = await import("../../src/units.ts");
  U.setUnit("mm");
  // show_side("back") of src-ui/bedst.rs: the back is on screen, the front is hidden
  const frontList = BF.front, backList = BF.back;
  BF.view = "back";
  BF.front = frontList; BF.back = backList;
  (await import("../../src/main.ts") as any).state.shapes = backList;
  const made = await cam.generateGcodeFull(backList);
  const sel = backList.filter((x: any) => cs.through.includes(x.id)).map((x: any) => SH.cloneShape(x));
  const thr = { n: TJ.setThroughDepth(sel), depths: sel.map((x: any) => x.millingDepth) };
  // as in refresh of twoh.rs (side = shown side)
  const partCount = (l: any[]) => new Set(l.map(s => s.groupId || s.id)).size;
  const x = BF.two;
  const status = t("two.status", { w: U.fmtLenShort(x.stock.w, 1), h: U.fmtLenShort(x.stock.h, 1), t: U.fmtLenShort(x.thickness, 2), u: U.unitName(),
    turn: t(x.flip === "lr" ? "two.turnLr" : "two.turnFb"), pins: x.pinsOn ? x.pins.length : 0, f: partCount(frontList), b: partCount(backList), side: t("two.back") });
  return { name: cs.name, lang: cs.lang, settings: cs.settings, project: saved, through: cs.through,
    gcode: made.gcode, warnings: made.warnings, none: made.none, thr, status };
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (main && at > 0) {
  process.stdout.write("\u0001" + JSON.stringify(await runCase(CASES[Number(process.argv[at + 1])])));
} else if (main) {
  const out = [];
  for (let i = 0; i < CASES.length; i++) {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${CASES[i].name}: ${r.stderr}`);
    out.push(JSON.parse(body));
    console.log(CASES[i].name);
  }
  writeFileSync(new URL("./fixtures/two-back-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
