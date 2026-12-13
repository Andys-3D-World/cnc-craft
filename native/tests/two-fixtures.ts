// REFERENCE OF THE APP for two-sided milling in the native trial app (native/src/twowin.rs). Runs the app's own code in
// node with the WebAssembly core: defaultSetup, defaultPins, mirrorShape, remapBackShape (src/twoSided.ts), partBoxes,
// pinWarnings, depthWarnings, setThroughDepth (src/twoSidedJob.ts), groupBounds and cloneShape (src/shapeTransform.ts),
// fmtLenShort and unitName (src/units.ts). The flow of the window (first setup, fit stock, status line, move to the other
// side) lives in the Rust windows src-ui/twoh.rs and src-ui/twosidedw.rs, which cannot run in node; it is written out below
// line for line (marked "as in …"). The beds are the stand-in of gcode-fixtures.ts (setupCase).
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/two-fixtures.ts
// writes native/tests/fixtures/two-twins.json; `cd native && cargo test --release two` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface TwoCase extends Case { move: string[]; through: string[]; next?: Record<string, unknown> }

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
const rect = (id: string, x: number, y: number, w: number, h: number, mode: string, extra: Record<string, unknown> = {}) =>
  ({ id, type: "rect", x: x * P, y: y * P, w: w * P, h: h * P, rotation: 0, millingMode: mode, millingDepth: -2, ...extra });
const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400 },
  { id: "a2", name: "Flat 2 mm", type: "endmill", diameter: 2, shankDia: 3.175, flutes: 2, stepZ: 0.5, feedrate: 600, rpm: 20000, plungeFeed: 200, wearOffset: 0.1 },
  { id: "a3", name: "V 90°", type: "vbit", diameter: 6, angle: 90, tipDia: 0.1, flutes: 1, stepZ: 1, feedrate: 800, rpm: 18000 },
]);
const st = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" };
const proj = (shapes: any[], two: unknown, w = 300, h = 200) => ({
  format: "cnc-craft-project", version: 1, bed: { w, h }, shapes, machineMode: "mill",
  ...(two === undefined ? {} : { beds: [{ name: "", done: false, n: shapes.length, mode: "mill", twoSided: two }], activeBed: 0 }),
});
const parts = [poly("f1", rectPts(40, 40, 120, 100), true, "pocket", { millingDepth: -10 }), circle("f2", 160, 70, 15, "outside", { millingDepth: -12, skinH: 0.6 }),
  rect("f3", 60, 120, 30, 20, "outside", { millingDepth: -18, groupId: "g1" }), circle("f4", 75, 130, 4, "inside", { millingDepth: -5, groupId: "g1" }),
  poly("f5", [pt(10, 10), pt(80, 30)], false, "on-line", { millingDepth: -1, link: { of: "f1" } })];
const backs = [poly("b1", rectPts(40, 40, 120, 100), true, "pocket", { millingDepth: -10, side: "back" }), circle("b2", 160, 70, 15, "outside", { millingDepth: -12, side: "back" })];
const setLr = { on: true, flip: "lr", stock: { x: 20, y: 20, w: 200, h: 140 }, thickness: 18, zRef: "spoil", pinsOn: true, pinDia: 6, pinDepth: 4, pins: [{ x: 120, y: 25 }, { x: 120, y: 155 }], pinsAuto: false, pinToolId: "a2" };
const setFb = { on: true, flip: "fb", zRef: "top", stock: { x: 30, y: 30, w: 180, h: 130 }, thickness: 20, pinsOn: true, pinDia: 8, pinDepth: 10, pins: [], pinsAuto: true };
const CASES: TwoCase[] = [
  { name: "two-first-en", lang: "en", settings: st, project: proj(parts, undefined), move: ["f2"], through: ["f1"] },
  { name: "two-lr-back-de", lang: "de", settings: st, project: proj([...parts, ...backs], setLr), move: ["f3"], through: ["f1", "f2", "f5"], next: { ...setLr, flip: "fb" } },
  { name: "two-fb-top-fr", lang: "fr", settings: st, project: proj([...parts, ...backs], setFb), move: ["f1", "f5"], through: ["f2", "f4"], next: { ...setFb, stock: { x: 10, y: 30, w: 220, h: 130 } } },
  { name: "two-off-kept-it", lang: "it", settings: st, project: proj([...parts, ...backs], { ...setLr, on: false }), move: [], through: [] },
  { name: "two-inch-small-nl", lang: "nl", settings: { ...st, cnc_craft_unit: "in" }, project: proj(parts.slice(0, 2), { ...setLr, stock: { x: -5, y: 20, w: 400, h: 60 }, pins: [{ x: 120, y: 75 }] }, 260, 180),
    move: ["f2"], through: ["f2"] },
  { name: "two-empty-pl", lang: "pl", settings: st, project: proj([], undefined, 150, 100), move: [], through: [] },
  { name: "two-no-tools-es", lang: "es", settings: {}, project: proj(parts.slice(0, 3), { ...setFb, pinsOn: false }), move: ["f1", "f2"], through: ["f3"] },
];

async function runCase(cs: TwoCase) {
  // setupCase takes "side" off the back shapes in place: keep the project as saved
  const saved = JSON.parse(JSON.stringify(cs.project));
  const { i18n } = await setupCase(cs);
  const t = i18n.t;
  const TS = await import("../../src/twoSided.ts");
  const TJ = await import("../../src/twoSidedJob.ts");
  const SH = await import("../../src/shapeTransform.ts") as any;
  const U = await import("../../src/units.ts");
  // the unit as after the start: units_init (src-ui/unitset.rs, not in node) sets the stored cnc_craft_unit
  U.setUnit((globalThis as any).localStorage.getItem("cnc_craft_unit") === "in" ? "in" : "mm");
  const BF = (await import("../../src/editor/beds.ts") as any).__bedFix;
  const bed = (cs.project as any).bed;
  const turnName = (s: any) => t(s.flip === "lr" ? "two.turnLr" : "two.turnFb");
  const partCount = (l: any[]) => new Set(l.map(s => s.groupId || s.id)).size;
  // as in fit_stock / first_setup of twoh.rs
  const fitStock = (s: any) => {
    const b = SH.groupBounds(BF.front);
    const ok = b && [b.minX, b.minY, b.maxX, b.maxY].every(Number.isFinite);
    if (!ok) { s.stock = { x: 20, y: 20, w: Math.max(10, Math.min(200, bed.w - 40)), h: Math.max(10, Math.min(150, bed.h - 40)) }; return; }
    const m = 20, r = (v: number) => Math.round(v * 10) / 10;
    const x0 = Math.max(0, b.minX / 2 - m), y0 = Math.max(0, b.minY / 2 - m), x1 = Math.min(bed.w, b.maxX / 2 + m), y1 = Math.min(bed.h, b.maxY / 2 + m);
    s.stock = { x: r(x0), y: r(y0), w: r(Math.max(10, x1 - x0)), h: r(Math.max(10, y1 - y0)) };
  };
  const firstSetup = () => { const s: any = TS.defaultSetup(); s.on = true; fitStock(s); s.pins = TS.defaultPins(s, TJ.partBoxes(s)); return s; };
  const first = firstSetup();
  const s: any = BF.two ?? first;
  // as in refresh of twoh.rs (the window shows the front)
  const status = () => {
    const on = !!(BF.two && BF.two.on === true);
    if (!BF.two || !on) { const kept = partCount(BF.back); return kept ? t("two.statusOffKept", { n: kept }) : t("two.statusOff"); }
    const x = BF.two;
    return t("two.status", { w: U.fmtLenShort(x.stock.w, 1), h: U.fmtLenShort(x.stock.h, 1), t: U.fmtLenShort(x.thickness, 2), u: U.unitName(),
      turn: turnName(x), pins: x.pinsOn ? x.pins.length : 0, f: partCount(BF.front), b: partCount(BF.back), side: t("two.front") });
  };
  const warn = BF.two?.on ? [...TJ.pinWarnings(BF.two), ...TJ.depthWarnings(BF.two)] : [];
  const mirror = BF.front.map((x: any) => TS.mirrorShape(SH.cloneShape(x), s));
  const remap = cs.next ? BF.back.map((x: any) => TS.remapBackShape(SH.cloneShape(x), s, cs.next as any)) : [];
  // "cut through" on copies of the chosen shapes (setThroughDepth changes them)
  const sel = BF.front.filter((x: any) => cs.through.includes(x.id)).map((x: any) => SH.cloneShape(x));
  const through = BF.two?.on ? { n: TJ.setThroughDepth(sel), depths: sel.map((x: any) => x.millingDepth) } : null;
  // as in to_other_side of twosidedw.rs (move: no new ids)
  let moved: any = null;
  if (BF.two?.on) {
    const pick = BF.front.filter((x: any) => cs.move.includes(x.id));
    if (!pick.length) moved = { log: t("two.selectFirst") };
    else {
      const groups = new Set(pick.map((x: any) => x.groupId).filter(Boolean));
      const all = BF.front.filter((x: any) => pick.includes(x) || (x.groupId && groups.has(x.groupId)));
      const copies = all.map((x: any) => TS.mirrorShape(SH.cloneShape(x), BF.two));
      for (const c of copies) { delete c.link; delete c.linkFrame; }
      const ids = new Set(all.map((x: any) => x.id));
      const front = BF.front.map((x: any) => SH.cloneShape(x));
      for (const x of front) if (x.link && typeof x.link.of === "string" && ids.has(x.link.of)) delete x.link;
      moved = { front: front.filter((x: any) => !ids.has(x.id)), back: copies, log: t("two.moved", { n: partCount(copies), side: t("two.back") }) };
    }
  }
  return { name: cs.name, lang: cs.lang, settings: cs.settings, project: saved, move: cs.move, through: cs.through, next: cs.next ?? null,
    first, status: status(), warn, mirror, remap, thr: through, moved };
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
  writeFileSync(new URL("./fixtures/two-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
