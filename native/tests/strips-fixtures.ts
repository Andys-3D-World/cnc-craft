// REFERENCE OF "JOINING STRIPS" (Extras → strips) for the twin test of the native trial app (native/src/stripswin.rs).
// The window lives in src-ui/cmdw.rs (strips_open) and the steps in src-ui/edcmd.rs (open_strips_dialog, strip_options,
// place_strips, cut_width); they need the browser, so here the same steps run headless with the app's own modules
// (toolForShape, cutForShape, effectiveLayer, getStock, forRust, rustNow "join_strips"), line for line.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/strips-fixtures.ts
// writes native/tests/fixtures/strips-twins.json; `cd native && cargo test --release strips` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface StripCase extends Case { sel: string[]; typed: Record<string, string> }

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
const project = (mode: string, w: number, h: number, shapes: unknown[], extra: Record<string, unknown> = {}) =>
  ({ format: "cnc-craft-project", version: 1, bed: { w, h }, shapes, machineMode: mode, ...extra });
const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000 },
  { id: "a2", name: "Flat 3 mm", type: "endmill", diameter: 3, flutes: 2, stepZ: 1, feedrate: 900, rpm: 20000 },
]);
const grid = (mode: string, extra: Record<string, unknown> = {}) => [
  poly("p1", rectPts(20, 20, 80, 60), true, mode, extra),
  poly("p2", rectPts(90, 20, 150, 60), true, mode, extra),
  poly("p3", rectPts(20, 70, 80, 110), true, mode, extra),
  circle("c1", 120, 90, 18, mode, extra),
  circle("h1", 50, 40, 6, "inside"),
];

const CASES: StripCase[] = [
  { name: "mill-all", lang: "en", settings: { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" }, project: project("mill", 300, 200, grid("outside")), sel: [], typed: {} },
  { name: "mill-sel-typed-de", lang: "de", settings: { cnc_craft_tool_library: tools }, project: project("mill", 300, 200, grid("outside")), sel: ["p1", "p2", "h1"],
    typed: { width: "4", height: "2.5", count: "3" } },
  { name: "mill-tool-a2", lang: "en", settings: { cnc_craft_tool_library: tools }, project: project("mill", 300, 200, grid("outside", { toolId: "a2" })), sel: [], typed: { count: "20", width: "0.1" } },
  { name: "mill-saved", lang: "en", settings: { cnc_craft_tool_library: tools, cnc_craft_strips_mill: JSON.stringify({ width: 7, height: 99, count: 1 }) },
    project: project("mill", 300, 200, grid("outside")), sel: [], typed: {} },
  { name: "mill-bad-text", lang: "en", settings: {}, project: project("mill", 300, 200, grid("outside")), sel: [], typed: { width: "abc", count: "-2" } },
  { name: "laser", lang: "en", settings: {}, project: project("laser", 300, 200, grid("outside")), sel: [], typed: {} },
  { name: "laser-fill-layer", lang: "fr", settings: {}, project: project("laser", 300, 200, grid("outside", { laserLayerId: "Lf" }), {
    laserLayers: [{ id: "Lf", name: "Fill", mode: "fill", power: 30, speed: 3000 }] }), sel: [], typed: {} },
  { name: "plasma", lang: "en", settings: {}, project: project("plasma", 400, 300, grid("outside")), sel: [], typed: { width: "6" } },
  { name: "mill-stock", lang: "en", settings: { cnc_craft_stock_mill: JSON.stringify({ w: 170, h: 130, x: 0, y: 0, thick: 18 }) },
    project: project("mill", 300, 200, grid("outside")), sel: [], typed: {} },
  { name: "mill-too-close", lang: "en", settings: {}, project: project("mill", 300, 200, [
    poly("a", rectPts(20, 20, 80, 60), true, "outside"), poly("b", rectPts(82, 20, 140, 60), true, "outside")]), sel: [], typed: {} },
  { name: "mill-nothing", lang: "en", settings: {}, project: project("mill", 300, 200, [poly("o", [pt(10, 10), pt(100, 50)], false, "on-line")]), sel: [], typed: {} },
];

async function runCase(c: StripCase) {
  const { shapes, mode, i18n } = await setupCase(c);
  const { t } = i18n;
  const logs: string[] = [];
  const log = (s: string) => logs.push(s);
  const { toolForShape } = await import("../../src/toolLibrary.ts");
  const { cutForShape } = await import("../../src/plasmaCuts.ts");
  const { effectiveLayer } = await import("../../src/laserLayers.ts");
  const { getStock } = await import("../../src/stock.ts");
  const { forRust } = await import("../../src/editor/shapeOpsRust.ts");
  const { rustNow } = await import("../../src/wasm/rustNow.ts");
  const key = "cnc_craft_strips_" + mode;
  // strip_options
  const stripOptions = () => {
    const wide = mode === "laser" ? 1 : mode === "plasma" ? 4 : 5;
    let s: any = null;
    try { s = JSON.parse(localStorage.getItem(key) || "null"); } catch { s = null; }
    const num = (k: string, d: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, typeof s?.[k] === "number" && Number.isFinite(s[k]) ? s[k] : d));
    return { width: num("width", wide, 0.2, 50), height: num("height", 1.5, 0.1, 50), count: num("count", 2, 1, 12) };
  };
  const o0 = stripOptions();
  // the window: fields (num0 = max(0, parseFloat || 0)), height only at the router
  const num0 = (v: string) => Math.max(0, Number.isNaN(parseFloat(v)) ? 0 : parseFloat(v));
  const typed = { width: String(o0.width), height: String(o0.height), count: String(o0.count), ...c.typed };
  const opts = { width: num0(typed.width), height: mode === "mill" ? num0(typed.height) : o0.height, count: num0(typed.count) };
  const stored = JSON.stringify(opts);
  localStorage.setItem(key, stored);
  const o = stripOptions();
  const sel = new Set(c.sel);
  const list = sel.size ? shapes.filter((s: any) => sel.has(s.id)) : shapes;
  // cut_width
  const cutWidth = (l: any[]) => {
    if (mode === "laser") return 0;
    const one = (s: any) => { const v = mode === "plasma" ? cutForShape(s)?.kerf : toolForShape(s)?.diameter; return typeof v === "number" && Number.isFinite(v) ? v : 0; };
    return l.filter(s => ["outside", "inside"].includes(String(s.millingMode || "outside"))).map(one).reduce((a, b) => Math.max(a, b), 0);
  };
  // place_strips
  const mine = new Set(list);
  const roles = shapes.map((s: any) => {
    if (s.foldLine || (mode === "plasma" && s.plasmaOp === "skip")) return "none";
    if (mode === "laser") { const lines = String(effectiveLayer(s)?.mode).includes("line"); return !lines ? "none" : mine.has(s) ? "auto" : "other"; }
    const how = String(s.millingMode || "outside");
    return how === "outside" && mine.has(s) ? "outer" : how === "inside" && mine.has(s) ? "hole" : "other";
  });
  const cut = mode === "laser" ? 0.05 : cutWidth(list);
  const st = getStock();
  const r = rustNow<any>("join_strips", { op: "strips", shapes: forRust(shapes), roles, strip: o.width, cut, count: o.count, sheet: [st.x, st.y, st.w, st.h] });
  const tabs = r.tabs as any[];
  for (const tb of tabs) {
    const s = shapes[tb.i]; if (!s) continue;
    s.tabMode = "manual"; s.tabPts = tb.pts; s.tabLen = o.width;
    if (mode === "mill" || !(Number(s.tabH) > 0)) s.tabH = o.height;
  }
  if (!tabs.length) log(t("strips.none")); else log(t("strips.done", { n: r.parts, k: r.links, f: r.toSheet }));
  if (r.loose.length > 0 && tabs.length) log(t("strips.loose", { n: r.loose.length }));
  for (const [k, kk] of [["island", "strips.island"], ["close", "strips.close"]]) if (r[k]) log(t(kk, { n: r[k] }));
  return { opts: [o0.width, o0.height, o0.count], stored, log: logs,
    tabs: shapes.map((s: any) => ({ id: s.id, tabMode: s.tabMode, tabPts: s.tabPts, tabLen: s.tabLen, tabH: s.tabH })) };
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (at >= 0) {
  const c = CASES[Number(process.argv[at + 1])];
  process.stdout.write("\u0001" + JSON.stringify(await runCase(c)));
} else if (main) {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: ${res.log.join(" / ")}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/strips-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
