// REFERENCE OF THE LATHE WINDOW (turning: stock, spindle, operations, tools, plan drawing, Load and Save) for the twin
// test of the native trial app (native/src/lathewin.rs). The window lives in src-ui/lathh.rs (WebAssembly, needs the
// browser); here the same steps run headless with the app's own modules: settings and tools as initLathe leaves them,
// what the user does in the window (fields, choices, operation and tool rows, add/remove), the plan from Rust
// (planFromDesign), the messages (issueTexts + power check), the rows the window shows, the state line, the material
// after n moves (lathe_state, as stateAt in lathh.rs), the program that Load and Save take (latheGcodeFromDesign), the
// info of the lathe section (src-ui/panelsw.rs) and what is stored. The steps are those of src-ui/lathh.rs line for line.
// Contours come from the app's lathe tests (tests/lathe.test.ts), drawn as shapes (half contour from the side).
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/lathe-fixtures.ts
// writes native/tests/fixtures/lathe-twins.json; `cd native && cargo test --release lathe` compares.
// Each case runs in its own node process (app modules read their settings once, when they are loaded).
// Long number rows (contour, stock, moves, material) are kept as digests (count, nulls, sum, weighted sum) – same order
// of adding in both, so the digests are exact too.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

type Act = (string | number | boolean | string[])[];
interface LtCase extends Case { acts?: Act[] }

const P = 2;
// contour point (z ≤ 0 along the axis, r = radius) as world pixels: x = 100 + z, y = 50 + r (axis "bottom" = lowest y)
const zr = (z: number, r: number) => ({ x: (100 + z) * P, y: (50 + r) * P });
const poly = (id: string, pts: { x: number; y: number }[], closed = false, extra: Record<string, unknown> = {}) => {
  const xs = pts.map(p => p.x), ys = pts.map(p => p.y);
  const x = Math.min(...xs), y = Math.min(...ys);
  return { id, type: "polyline", points: pts, closed, x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y, rotation: 0, millingMode: "on-line", millingDepth: -2, ...extra };
};
const contour = (id: string, pts: [number, number][], extra: Record<string, unknown> = {}) => poly(id, pts.map(([z, r]) => zr(z, r)), false, extra);
const project = (shapes: unknown[], extra: Record<string, unknown> = {}) =>
  ({ format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes, machineMode: "lathe", ...extra });

// contours of tests/lathe.test.ts
const SHAFT: [number, number][] = [[0, 0], [0, 6], [-15, 6], [-15, 10], [-30, 10], [-40, 13]];
const VALLEY: [number, number][] = [[0, 0], [0, 10], [-10, 10], [-20, 7], [-30, 10], [-40, 10]];
const STEEP: [number, number][] = [[0, 0], [0, 10], [-15, 10], [-15, 6], [-25, 6], [-25, 10], [-40, 10]];
const KNOB: [number, number][] = [[0, 0], [0, 5], [-1, 6], [-12, 6], [-14, 12], [-20, 9], [-30, 12], [-38, 12]];

const ops = (o: Record<string, Record<string, unknown>>) => ([["face", "l1"], ["rough", "l1"], ["finish", "l2"], ["drill", "l4"], ["groove", "l3"], ["part", "l3"]] as [string, string][])
  .map(([kind, tool]) => ({ kind, tool, on: kind in o, ...(o[kind] || {}) }));
const lathe = (o: Record<string, Record<string, unknown>>, job: Record<string, unknown> = {}, more: Record<string, unknown> = {}) =>
  ({ cnc_craft_lathe: JSON.stringify({ job: { stockD: 30, faceAllow: 1, stickOut: 60, margin: 3, allowX: 0.2, allowZ: 0.05, vc: 90, maxRpm: 1500, safeX: 3, safeZ: 5, clear: 0.5, tailOn: false, tailD: 8, tailZ: 0, ops: ops(o), ...job }, ...more }) });
const T = [
  { id: "l1", num: 1, name: "CCMT 80 R0.4", type: "turn", hand: "R", nose: 0.4, kappa: 95, eps: 80, width: 0, dia: 0, ap: 0.5, feed: 0.1, vcPct: 100 },
  { id: "l2", num: 2, name: "VCMT 35 R0.2", type: "turn", hand: "R", nose: 0.2, kappa: 93, eps: 35, width: 0, dia: 0, ap: 0.2, feed: 0.05, vcPct: 120 },
  { id: "l3", num: 3, name: "MGMN 2 mm", type: "groove", hand: "N", nose: 0, kappa: 90, eps: 0, width: 2, dia: 0, ap: 0.8, feed: 0.03, vcPct: 40 },
  { id: "l4", num: 4, name: "HSS 5 mm", type: "drill", hand: "N", nose: 0, kappa: 90, eps: 0, width: 0, dia: 5, ap: 2, feed: 0.05, vcPct: 25 },
];
const tools = (list: unknown[]) => ({ cnc_craft_lathe_tools: JSON.stringify(list) });
const shaft = () => project([contour("s1", SHAFT)]);
const all3 = { face: {}, rough: {}, finish: {} };

const CASES: LtCase[] = [
  { name: "defaults-empty", lang: "en", settings: {}, project: project([]) },
  { name: "defaults-shaft", lang: "en", settings: {}, project: shaft() },
  { name: "shaft-three-ops", lang: "en", settings: lathe(all3), project: shaft() },
  { name: "shaft-rough-only-de", lang: "de", settings: lathe({ face: {}, rough: {} }), project: shaft() },
  { name: "valley-l2", lang: "en", settings: lathe({ face: {}, rough: { tool: "l2" }, finish: {} }), project: project([contour("v1", VALLEY)]) },
  { name: "steep-finish-l1", lang: "fr", settings: lathe({ face: {}, rough: {}, finish: { tool: "l1" } }), project: project([contour("v2", STEEP)]) },
  { name: "steep-l2", lang: "en", settings: lathe(all3), project: project([contour("v2", STEEP)]) },
  { name: "finish-deep", lang: "en", settings: lathe({ face: {}, finish: {} }), project: shaft() },
  { name: "everything", lang: "en", settings: lathe({ face: {}, rough: {}, finish: {}, drill: { depth: 12 }, groove: { z: -28, width: 5, d: 14 }, part: {} }), project: shaft() },
  { name: "stick-out-short", lang: "en", settings: lathe({ face: {} }, { stickOut: 41 }), project: shaft() },
  { name: "stock-small", lang: "es", settings: lathe({ face: {} }, { stockD: 25 }), project: shaft() },
  { name: "wrong-tool", lang: "en", settings: lathe({ rough: { tool: "l3" } }), project: shaft() },
  { name: "no-tool", lang: "it", settings: lathe({ rough: { tool: "nix" } }), project: shaft() },
  { name: "tail-face", lang: "en", settings: lathe({ face: {} }, { tailOn: true }), project: shaft() },
  { name: "tail-drill", lang: "nl", settings: lathe({ drill: { depth: 5 } }, { tailOn: true }), project: shaft() },
  { name: "groove-narrow", lang: "en", settings: lathe({ groove: { z: -10, width: 1, d: 8 } }), project: shaft() },
  { name: "tool-bad", lang: "en", settings: { ...lathe({ rough: {} }), ...tools([{ ...T[0], feed: 0 }, ...T.slice(1)]) }, project: shaft() },
  { name: "slender", lang: "pl", settings: lathe({ face: {} }, { stickOut: 130 }), project: shaft() },
  { name: "part-off", lang: "en", settings: lathe({ face: {}, rough: {}, finish: {}, part: {} }), project: shaft() },
  { name: "knob-groove-part", lang: "de", settings: lathe({ face: {}, rough: { tool: "l2" }, finish: {}, groove: { z: -10, width: 3, d: 9 }, part: {} }), project: project([contour("k1", KNOB)]) },
  { name: "power-low-steel", lang: "en", settings: lathe(all3, {}, { watt: 50, material: "steel" }), project: shaft() },
  { name: "dia-rear-m4", lang: "en", settings: lathe(all3, {}, { out: { xMode: "dia", xSign: -1, spindle: "m8", dir: "M4" }, post: "rear" }), project: shaft() },
  { name: "g7-hand", lang: "de", settings: { ...lathe(all3, {}, { out: { xMode: "g7", xSign: 1, spindle: "hand", dir: "M3" } }), cnc_craft_gcode_lines: JSON.stringify({ lathe: { start: "M8", end: "M9" } }) }, project: shaft() },
  { name: "axis-middle", lang: "en", settings: lathe(all3, {}, { axis: "middle" }), project: project([poly("c1", [zr(0, -8), zr(0, 8), zr(-30, 8), zr(-30, -8)], true)]) },
  { name: "axis-zero", lang: "en", settings: lathe(all3, {}, { axis: "zero" }), project: shaft() },
  { name: "own-profile", lang: "en", settings: lathe(all3, {}, { profile: ["s2"] }), project: project([contour("s1", SHAFT), contour("s2", VALLEY)]) },
  { name: "circle-and-keepout", lang: "en", settings: lathe(all3), project: project([contour("s1", SHAFT),
    { id: "z1", type: "circle", x: 40, y: 40, w: 10, h: 10, rotation: 0, millingMode: "on-line", keepOut: { height: 5, margin: 2 } }]) },
  { name: "edit-fields", lang: "en", settings: lathe(all3), project: shaft(),
    acts: [["field", "stockD", "32"], ["field", "stickOut", "70"], ["field", "vc", "abc"], ["field", "maxRpm", "99999"], ["field", "allowX", "0,3"], ["field", "safeZ", "8"], ["watt", "400"], ["watt", "5"]] },
  { name: "pick-material", lang: "de", settings: lathe(all3), project: shaft(),
    acts: [["pick", "material", "alu"], ["pick", "axis", "middle"], ["pick", "xMode", "g8"], ["pick", "xSign", "-1"], ["pick", "post", "rear"], ["pick", "spindle", "hand"], ["pick", "dir", "M4"]] },
  { name: "tail-on-off", lang: "en", settings: lathe({ rough: {} }), project: shaft(), acts: [["tail", true], ["field", "tailD", "10"], ["field", "tailZ", "2"]] },
  { name: "ops-rows", lang: "en", settings: lathe(all3), project: shaft(),
    acts: [["opOn", 3, true], ["opCell", 3, 0, "8"], ["opOn", 4, true], ["opCell", 4, 0, "-20"], ["opCell", 4, 1, "4"], ["opCell", 4, 2, "15"], ["opCell", 4, 2, "-1"], ["opTool", 0, "l2"]] },
  { name: "add-groove-del", lang: "en", settings: lathe({ face: {}, rough: {}, groove: { z: -12, width: 2, d: 10 } }), project: shaft(),
    acts: [["addGroove"], ["opCell", 5, 0, "-25"], ["addGroove"], ["opDel", 4], ["opOn", 6, true], ["opCell", 6, 0, "4"]] },
  { name: "tool-rows", lang: "en", settings: lathe(all3), project: shaft(),
    acts: [["toolCell", 0, 1, "0.8"], ["toolCell", 0, 4, "1"], ["toolCell", 1, 0, "7"], ["toolName", 1, "Mein (Platte)"], ["toolHand", 1, "L"], ["toolCell", 0, 2, "200"], ["toolCell", 2, 1, "3"]] },
  { name: "add-tools", lang: "it", settings: lathe(all3), project: shaft(),
    acts: [["addTool", "turn"], ["addTool", "drill"], ["opTool", 1, "l5"], ["toolDel", 0], ["addTool", "groove"]] },
  { name: "tools-start-empty-type", lang: "en", settings: { ...lathe(all3), ...tools([T[0]]) }, project: shaft(),
    acts: [["addTool", "groove"], ["addTool", "drill"], ["opOn", 3, true], ["opOn", 5, true]] },
  { name: "take-selection", lang: "en", settings: lathe(all3), project: project([contour("s1", SHAFT), contour("s2", VALLEY)]), acts: [["take", ["s2"]]] },
  { name: "take-nothing", lang: "de", settings: lathe(all3, {}, { profile: ["s2"] }), project: project([contour("s1", SHAFT), contour("s2", VALLEY)]), acts: [["take", []]] },
  { name: "take-too-big", lang: "en", settings: lathe(all3), project: project([contour("s1", SHAFT), contour("s3", [[0, 0], [0, 25], [-20, 25]])]), acts: [["take", ["s3"]]] },
  { name: "broken-settings", lang: "en", settings: { cnc_craft_lathe: "{nope", cnc_craft_lathe_tools: JSON.stringify([{ id: "x", type: "laser" }]) }, project: shaft() },
];

/** count, nulls, sum, weighted sum (index + 1) of a number row – nulls / NaN left out */
function digest(a: (number | null)[] | Float64Array) {
  let nul = 0, s = 0, w = 0;
  const arr = Array.from(a as ArrayLike<number | null>);
  arr.forEach((v, i) => { if (v === null || !Number.isFinite(v)) { nul++; return; } s += v; w += (i + 1) * v; });
  return { n: arr.length, nul, s, w };
}

async function runCase(c: LtCase) {
  const { shapes, i18n } = await setupCase(c);
  const { t } = i18n;
  const logs: string[] = [];
  const log = (s: string) => logs.push(s);
  const J = await import("../../src/lathe/latheJob.ts");
  const { rpmFor } = await import("../../src/lathe/turn.ts");
  const { latheToolForRust } = await import("../../src/lathe/latheRust.ts");
  const { rustNow } = await import("../../src/wasm/rustNow.ts");
  const MATERIALS: [string, number, number][] = [["alu", 150, 800], ["brass", 120, 900], ["steel", 90, 2000], ["stainless", 60, 2400], ["plastic", 150, 300]];
  const LIM: Record<string, [number, number]> = { stockD: [1, 1000], stickOut: [1, 3000], faceAllow: [0, 20], margin: [0.5, 50], tailD: [0, 500], tailZ: [-3000, 200],
    vc: [1, 1000], maxRpm: [10, 10000], safeX: [1, 100], safeZ: [1, 200], clear: [0.1, 5], allowX: [0, 3], allowZ: [0, 3] };
  const want = (k: string) => (k === "face" || k === "rough" || k === "finish" ? "turn" : k === "drill" ? "drill" : k === "groove" || k === "part" ? "groove" : undefined);
  const s: any = J.latheSettings, j: any = s.job;
  const tools = () => J.latheTools as any[];

  // rows (draw_ops / draw_tools): what they show, and what a cell changes
  type Cel = { label: string; val: unknown; lo: number; hi: number; set: (v: number) => void };
  const cell = (label: string, val: unknown, set: (v: number) => void, lo: number, hi: number): Cel => ({ label, val, lo, hi, set });
  let opCells: Cel[][] = [], toolCells: Cel[][] = [], toolSet: { list: any[]; xs: any[] } = { list: [], xs: [] };
  let opRows: unknown[] = [], toolRows: unknown[] = [];
  const drawOps = () => {
    const all = tools();
    opCells = []; opRows = [];
    for (const o of j.ops) {
      const ts = all.filter(x => x.type === want(o.kind));
      if (!ts.some(x => x.id === o.tool) && ts.length) o.tool = ts[0].id;
      const cells: Cel[] = [];
      const x = all.find(q => q.id === o.tool);
      if (o.kind === "drill") cells.push(cell(t("lathe.depth"), o.depth ?? 10, v => { o.depth = v; }, 0.1, 1000));
      if (o.kind === "groove") {
        cells.push(cell("Z", o.z ?? -10, v => { o.z = v; }, -3000, 0));
        cells.push(cell(t("lathe.width"), o.width ?? 2, v => { o.width = v; }, 0.1, 500));
        cells.push(cell("Ø", o.d ?? 10, v => { o.d = v; }, 0, 1000));
      }
      if (o.kind === "part") cells.push(cell(t("lathe.partD"), o.d ?? 0, v => { o.d = v; }, 0, 1000));
      const info = x ? t("lathe.opInfo", { n: rpmFor(j.vc * x.vcPct / 100, o.kind === "drill" ? x.dia : j.stockD, j.maxRpm), f: x.feed, a: x.ap }) : "";
      opRows.push({ on: o.on, label: t("lathe.op." + o.kind), tools: ts.map(q => ({ id: q.id, label: `T${q.num} ${q.name}`, sel: q.id === o.tool })),
        cells: cells.map(c => ({ label: c.label, val: String(c.val) })), info, del: o.kind === "groove" && j.ops.filter((q: any) => q.kind === "groove").length > 1 });
      opCells.push(cells);
    }
  };
  const keep = (list: any[]) => J.setLatheTools(list);
  const drawTools = () => {
    const list = tools(), xs = list.slice();
    toolSet = { list, xs }; toolCells = []; toolRows = [];
    for (const x of xs) {
      const pk = (k: string, round = false) => (v: number) => { x[k] = round ? Math.round(v) : v; keep(list); };
      const num = cell("T", x.num, pk("num", true), 0, 999);
      const more: Cel[] = [];
      if (x.type === "turn") { more.push(cell("R", x.nose, pk("nose"), 0, 10)); more.push(cell(t("lathe.kappa"), x.kappa, pk("kappa"), 30, 117)); more.push(cell(t("lathe.eps"), x.eps, pk("eps"), 10, 120)); }
      if (x.type === "groove") more.push(cell(t("lathe.width"), x.width, pk("width"), 0.3, 20));
      if (x.type === "drill") more.push(cell("Ø", x.dia, pk("dia"), 0.3, 100));
      more.push(cell("ap", x.ap, pk("ap"), 0.01, 20));
      more.push(cell(t("lathe.feedRev"), x.feed, pk("feed"), 0.001, 2));
      more.push(cell("vc %", x.vcPct, pk("vcPct"), 1, 500));
      toolRows.push({ num: { label: "T", val: String(x.num), lo: 0, hi: 999 }, name: x.name, type: t("lathe.type." + x.type), hand: x.type === "turn" ? x.hand : null,
        cells: more.map(c => ({ label: c.label, val: String(c.val) })), del: xs.length > 1 });
      toolCells.push([num, ...more]);
    }
  };
  const cellIn = (c: Cel | undefined, raw: string) => {
    if (!c) return;
    const v = parseFloat(raw);
    if (Number.isFinite(v) && v >= c.lo && v <= c.hi) c.set(v);
  };

  drawOps(); drawTools();
  for (const a of c.acts ?? []) {
    const [k, x, y, z] = a as any[];
    if (k === "field") { const l = LIM[x]; const v = parseFloat(y); if (l && v >= l[0] && v <= l[1]) j[x] = v; }
    else if (k === "watt") { const v = parseFloat(x); if (v >= 10 && v <= 50000) s.watt = v; }
    else if (k === "tail") j.tailOn = x;
    else if (k === "pick") {
      if (x === "axis") s.axis = y; else if (x === "spindle") s.out.spindle = y; else if (x === "dir") s.out.dir = y; else if (x === "xMode") s.out.xMode = y;
      else if (x === "xSign") s.out.xSign = y === "-1" ? -1 : 1;
      else if (x === "material") { s.material = y; const m = MATERIALS.find(q => q[0] === y); if (m) j.vc = m[1]; }
      else if (x === "post") s.post = y === "rear" ? "rear" : "front";
    }
    else if (k === "opOn") { const o = j.ops[x]; if (o) o.on = y; }
    else if (k === "opTool") { const o = j.ops[x]; if (o) o.tool = y; }
    else if (k === "opCell") cellIn(opCells[x]?.[y], z);
    else if (k === "opDel") j.ops.splice(x, 1);
    else if (k === "addGroove") {
      const i = j.ops.findIndex((o: any) => o.kind === "part"), gr = j.ops.find((o: any) => o.kind === "groove");
      j.ops.splice(i, 0, gr ? { ...gr, on: true } : { on: true });
    }
    else if (k === "toolCell") cellIn(toolCells[x]?.[y], z);
    else if (k === "toolName" || k === "toolHand") { const tx = toolSet.xs[x]; if (tx) { tx[k === "toolName" ? "name" : "hand"] = y; keep(toolSet.list); } }
    else if (k === "toolDel") { if (toolSet.xs[x]) J.setLatheTools(toolSet.list.filter((_, q) => q !== x)); }
    else if (k === "addTool") {
      const list = tools(), base = list.find(q => q.type === x);
      let i = 1; while (list.some(q => q.id === "l" + i)) i++;
      const num = Math.max(0, ...list.map(q => q.num)) + 1;
      J.setLatheTools([...list, { ...(base || { hand: "R", nose: 0.4, kappa: 95, eps: 80, width: 2, dia: 5, ap: 0.5, feed: 0.05, vcPct: 50 }), id: "l" + i, num, type: x, name: t("lathe.type." + x) }]);
    }
    else if (k === "take") {
      // lathe section (src-ui/panelsw.rs): the selected shapes become the contour
      s.profile = (x as string[]).slice();
      J.saveLathe();
      const p = J.planFromDesign(shapes), m = J.issueTexts(p);
      if ((x as string[]).length) log(t("lathe.taken", { n: (x as string[]).length, l: p.partLen.toFixed(1) }));
      else log(t("lathe.infoAll"));
      for (const h of m.hard.slice(0, 2)) log(`${t("log.warning")} ${h}`);
    }
    J.saveLathe();
    drawTools(); drawOps();
  }

  // refresh()
  const plan = J.planFromDesign(shapes);
  const m = J.issueTexts(plan);
  const kc = (MATERIALS.find(q => q[0] === s.material) || [0, 0, 2000])[2];
  for (const o of j.ops) {
    if (!(o.on && o.kind === "rough")) continue;
    const x = tools().find(q => q.id === o.tool);
    if (!x) continue;
    const p = j.vc * x.vcPct / 100 * x.ap * x.feed * kc / 60;
    if (p > s.watt * 0.6) m.soft.push(t("lathe.power", { p: Math.round(p), w: s.watt }));
  }
  const lines = [...m.hard.map(x => "⛔ " + x), ...m.soft.map(x => "⚠ " + x)];
  const ok = m.hard.length === 0 && plan.runs.length > 0;
  const total = plan.runs.reduce((n, r) => n + r.moves.length, 0);
  // the material after n moves (stateAt, from the start each time – the window goes on from the last state, same result)
  const stateAt = (n: number) => {
    const runs = plan.runs.map(r => ({ tool: latheToolForRust(r.tool), moves: r.moves.map(mv => ({ rapid: mv.rapid, z: mv.z, r: mv.r })) }));
    const job = { z0: plan.grid.z0, h: plan.grid.h, n: plan.grid.n, s: Array.from(plan.stock, v => (Number.isFinite(v) ? v : null)), drill: [0, 0], from: 0, to: n,
      startZ: j.faceAllow + j.safeZ, startR: j.stockD / 2 + j.safeX, runs };
    const r: any = rustNow("lathe_state", { job });
    const tip = r.tip ? { z: r.tip.z, r: r.tip.r, run: r.tip.run } : null;
    const op = r.tip ? j.ops.indexOf(plan.runs[r.tip.run].op) : -1;
    const text = op >= 0 && n < total ? t("lathe.op." + j.ops[op].kind) : t("lathe.time", { m: Math.max(1, Math.round(plan.seconds / 60)) });
    return { pos: n, s: digest(r.s), drill: r.drill, tip, op, text };
  };
  const positions = [...new Set([0, 1, Math.floor(total / 3), Math.floor(total / 2), total - 1, total].filter(n => n >= 0 && n <= total))];
  const states = positions.map(stateAt);
  const planOut = {
    runs: plan.runs.map(r => ({ op: j.ops.indexOf(r.op), tool: tools().indexOf(r.tool), rpm: r.rpm, passes: r.passes, rpms: r.rpms,
      moves: { n: r.moves.length, rapid: r.moves.filter(mv => mv.rapid).length, z: digest(r.moves.map(mv => mv.z)), r: digest(r.moves.map(mv => mv.r)), feed: digest(r.moves.map(mv => mv.feed)) } })),
    issues: plan.issues, grid: plan.grid, profile: digest(plan.profile), stock: digest(plan.stock), left: digest(plan.left), seconds: plan.seconds, partLen: plan.partLen,
  };
  const blocked = plan.issues.some(i => i.hard);
  // Load and Save take the same program (latheGcodeFromDesign); both stop when the plan has a hard message
  const g = J.latheGcodeFromDesign(shapes);
  // lathe section info (lathe_refresh in src-ui/panelsw.rs)
  const own = shapes.filter((x: any) => (s.profile as string[]).includes(x.id)).length;
  const info = `${t("lathe.info", { d: j.stockD, n: j.ops.filter((o: any) => o.on).length })}\n${own > 0 ? t("lathe.infoOwn", { n: own }) : t("lathe.infoAll")}`;
  const stored = localStorage.getItem("cnc_craft_lathe"), storedTools = localStorage.getItem("cnc_craft_lathe_tools");
  // the window's settings before closing; then close: setLatheSettings(latheSettings)
  const open = JSON.parse(JSON.stringify(J.latheSettings));
  J.setLatheSettings(J.latheSettings);
  return {
    log: logs, s: open, tools: tools(), opRows, toolRows, msg: [lines.join("\n"), m.hard.length ? "red" : "amber"], ok, total, plan: planOut, states,
    blocked, gcode: { gcode: g.gcode, warnings: g.warnings, notes: g.notes }, info, stored, storedTools, closed: localStorage.getItem("cnc_craft_lathe"),
  };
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
    console.log(`${c.name}: ${res.total} moves, ${res.plan.issues.length} issues, ${res.gcode.gcode ? res.gcode.gcode.split("\n").length + " lines" : "no G-code"}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/lathe-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
