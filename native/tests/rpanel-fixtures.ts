// REFERENCE OF THE RIGHT PANEL'S SHAPE FIELDS for the twin test of the native trial app (native/src/rpanel.rs).
// The panel lives in src-ui/propin.rs, src-ui/toolpkw.rs, src-ui/laserw.rs, src-ui/plasmaw.rs (Leptos, needs the browser)
// and src/offsetModes.ts. Each case opens a small project like gcode-fixtures.ts, then does what the panel does:
// - path-mode buttons: the app's own bindOffsetModes (src/offsetModes.ts) with fake buttons, clicked,
// - fields (depth, start height, finish, mill direction, lead, trochoidal, flute, tabs, onion skin): the handlers of
//   src-ui/propin.rs written out below with the app's own helpers (troFits, fluteFits, skinFacts, autoFractions, cleanMillDir …),
// - tool / rest tool / laser layer / plasma cut / plasma operation: the field set or deleted as toolpkw.rs, laserw.rs and
//   plasmaw.rs do it,
// - page fields the app reads while computing (dim-depth for shapes without a depth, dim-pocket-strategy).
// Then the G-code (generateGcodeFull, without post-processor) and the shapes are recorded. New ids are random in the app:
// ids that were not in the project are numbered in order of appearance here and in the test.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/rpanel-fixtures.ts
// writes native/tests/fixtures/rpanel-twins.json; `cd native && cargo test --release rpanel` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

type Step = { sel: string[]; mode?: string; edit?: string; f?: Record<string, unknown>; set?: string; value?: string | null; plasmaOp?: string };
interface PanelCase extends Case { steps: Step[]; inputs?: Record<string, string> }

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

const CASES: PanelCase[] = [
  {
    name: "panel-tabs-skin", lang: "en", settings: {},
    project: project("mill", [poly("r1", rectPts(20, 20, 90, 70), true, "outside", { millingDepth: -6 }), circle("c1", 140, 50, 20, "outside", { millingDepth: -6 }), poly("p1", rectPts(40, 100, 80, 140), true, "pocket")]),
    steps: [
      { sel: ["r1", "c1", "p1"], edit: "tabN", f: { tab_n: "3.4", tab_w: "6", tab_h: "2" } },
      { sel: ["c1"], edit: "tabMode", f: { tab_mode: "manual", tab_n: "3.4", tab_w: "6", tab_h: "2" } },
      { sel: ["c1"], edit: "tabW", f: { tab_mode: "manual", tab_n: "8", tab_w: "4", tab_h: "2" } },
      { sel: ["r1", "c1", "p1"], edit: "skin", f: { skin_on: true, skin_h: "0.5", skin_cut: true, skin_feed: "300" } },
    ],
  },
  {
    name: "panel-start-lead-finish", lang: "de", settings: {},
    project: project("mill", [poly("r1", rectPts(20, 20, 90, 70), true, "outside"), poly("p1", rectPts(120, 20, 170, 60), true, "pocket", { millingDepth: -3 }), poly("i1", rectPts(130, 30, 150, 45), true, "inside", { millingDepth: -5 })]),
    steps: [
      { sel: ["r1"], edit: "depth", f: { depth: "-4.5" } },
      { sel: ["i1"], edit: "start", f: { start_kind: "pocket" } },
      { sel: ["r1"], edit: "start", f: { start_kind: "own", start_mm: "1.5" } },
      { sel: ["r1", "i1"], edit: "lead", f: { lead_in: true, lead_out: true, lead_type: "line", lead_len: "2.5" } },
      { sel: ["r1"], edit: "finish", f: { finish: "0.3" } },
      { sel: ["r1", "p1"], edit: "millDir", f: { mill_dir: "conventional" } },
    ],
  },
  {
    name: "panel-tro-flute", lang: "en", settings: {},
    project: project("mill", [circle("c1", 60, 60, 25, "outside", { millingDepth: -4 }), poly("l1", [pt(120, 30), pt(160, 70), pt(200, 40)], false, "on-line", { millingDepth: -3 })]),
    steps: [
      { sel: ["c1", "l1"], edit: "tro", f: { tro: true, tro_w: "150", tro_step: "8", tro_down: "0.5" } },
      { sel: ["c1", "l1"], edit: "flute", f: { flute: true, flute_in: "30", flute_start: "10", flute_out: "25", flute_end: "5", flute_linear: true } },
    ],
  },
  {
    name: "panel-modes-join", lang: "en", settings: {},
    inputs: { "dim-depth": "-3", "dim-pocket-strategy": "spiral" },
    project: project("mill", [
      poly("l1", [pt(10, 10), pt(60, 10), pt(35, 50)], false, "on-line", { toolId: "x" }),
      poly("l2", [pt(35, 50), pt(10, 10)], false, "on-line"),
      poly("r1", rectPts(100, 10, 200, 110), true, "on-line"),
      poly("r2", rectPts(120, 30, 160, 70), true, "on-line"),
      poly("o1", [pt(220, 10), pt(260, 40)], false, "on-line"),
      { id: "nd", type: "polyline", points: rectPts(20, 120, 60, 160), closed: true, x: 40, y: 240, w: 80, h: 80, rotation: 0, millingMode: "outside" },
    ]),
    steps: [
      { sel: ["l1", "l2", "r1", "r2", "o1"], mode: "part" },
      { sel: ["r2"], mode: "pocket" },
      { sel: ["nd"], mode: "pocket" },
    ],
  },
  {
    name: "panel-drill-engrave-face", lang: "en", settings: {},
    project: project("mill", [circle("c1", 30, 30, 4, "outside"), circle("c2", 60, 30, 3, "outside"), poly("l1", [pt(10, 80), pt(80, 90)], false, "on-line"), poly("r1", rectPts(100, 20, 180, 80), true, "outside")]),
    steps: [
      { sel: ["c1", "c2", "l1"], mode: "drill" },
      { sel: ["r1"], mode: "engrave" },
      { sel: [], mode: "face" },
    ],
  },
  {
    name: "panel-tools", lang: "en", settings: { cnc_craft_tool_library: ownTools, cnc_craft_active_tool_id: "a1" },
    project: project("mill", [poly("r1", rectPts(20, 20, 90, 70), true, "outside", { toolId: "a1" }), poly("p1", rectPts(120, 20, 170, 60), true, "pocket"), poly("v1", rectPts(20, 100, 60, 140), true, "vcarve", { vStart: 1 })]),
    steps: [
      { sel: ["r1"], set: "toolId", value: null },
      { sel: ["p1"], set: "toolId", value: "a2" },
      { sel: ["p1"], set: "restToolId", value: "a2" },
      { sel: ["p1"], set: "restToolId", value: null },
      { sel: ["v1"], set: "toolId", value: "a3" },
      { sel: ["v1"], mode: "vcarve" },
    ],
  },
  {
    name: "panel-laser-layers", lang: "en", settings: {},
    project: project("laser", [poly("r1", rectPts(20, 20, 90, 70), true, "outside"), circle("c1", 140, 50, 20, "outside")]),
    steps: [
      { sel: ["r1"], set: "laserLayerId", value: "L3" },
      { sel: ["r1", "c1"], edit: "tabN", f: { tab_n: "2", tab_w: "3", tab_h: "1.5" } },
    ],
  },
  {
    name: "panel-plasma", lang: "en", settings: {},
    project: project("plasma", [poly("r1", rectPts(20, 20, 120, 90), true, "outside"), circle("c1", 50, 50, 3, "outside"), circle("c2", 90, 50, 10, "outside"), poly("o1", [pt(150, 20), pt(200, 80)], false, "on-line")]),
    steps: [
      { sel: ["r1", "c1", "c2", "o1"], mode: "part" },
      { sel: ["c1"], plasmaOp: "spot" },
      { sel: ["c2"], plasmaOp: "skip" },
      { sel: ["c2"], plasmaOp: "auto" },
      { sel: ["o1"], set: "plasmaCutId", value: "C2" },
    ],
  },
];

// ------------------------------------------------------------------ the panel, as src-ui/propin.rs and offsetModes.ts
const DEF: Record<string, unknown> = {
  depth: "-2.0", start_kind: "", start_mm: "2", finish: "0", mill_dir: "", lead_in: false, lead_out: false, lead_type: "arc", lead_len: "3",
  tro: false, tro_w: "160", tro_step: "10", tro_down: "", flute: false, flute_in: "20", flute_start: "0", flute_out: "20", flute_end: "0",
  flute_linear: false, tab_mode: "auto", tab_n: "0", tab_w: "5", tab_h: "1.5", skin_on: false, skin_h: "0.3", skin_cut: false, skin_feed: "",
};

async function runCase(c: PanelCase) {
  const { shapes, cam } = await setupCase(c);
  const g = globalThis as any;
  const { troFits, TRO_DEFAULT, TRO_W_MIN, TRO_W_MAX, TRO_STEP_MIN, TRO_STEP_MAX } = await import("../../src/trochoid.ts");
  const { fluteFits, FLUTE_DEFAULT } = await import("../../src/fluting.ts");
  const { LEAD_DEFAULT_LEN, LEAD_MIN, LEAD_MAX } = await import("../../src/millLead.ts");
  const { skinFacts, SKIN_DEFAULT, SKIN_MIN, SKIN_MAX, SKIN_FEED_MIN } = await import("../../src/onionSkin.ts");
  const { autoFractions } = await import("../../src/tabs.ts");
  const { cleanMillDir } = await import("../../src/millDir.ts");
  const { PLASMA_OPS } = await import("../../src/plasmaSpot.ts");
  const MAIN = await import("../../src/main.ts") as any;
  // the page: fields the app reads while computing, buttons of the path modes (bindOffsetModes)
  const inputs: Record<string, { value: string }> = { "bed-w": { value: String((c.project as any).bed.w) }, "bed-h": { value: String((c.project as any).bed.h) }, "dim-depth": { value: "-2.0" }, "dim-pocket-strategy": { value: "linear" } };
  for (const [k, v] of Object.entries(c.inputs ?? {})) inputs[k] = { value: v };
  const buttons: Record<string, { addEventListener: (e: string, f: () => void) => void; click?: () => void }> = {};
  const any = (): any => new Proxy(function () {}, { get: (_t, k) => (k === Symbol.toPrimitive ? () => "" : k === "then" ? undefined : any()), apply: () => any(), construct: () => any(), set: () => true });
  g.document = new Proxy({}, {
    get: (_t, k) => (k === "getElementById" ? (id: string) => inputs[id] ?? (id.startsWith("cam-") ? (buttons[id] ??= { addEventListener: (_e: string, f: () => void) => { buttons[id].click = f; } }) : null)
      : k === "querySelector" ? () => null : k === "querySelectorAll" ? () => [] : any()),
  });
  const state: any = { shapes, selectedShapeIds: [] as string[] };
  const log: string[] = [];
  const { bindOffsetModes } = await import("../../src/offsetModes.ts");
  bindOffsetModes(state, () => {}, (t: string) => log.push(t));
  const clamp = (lo: number, hi: number, v: number) => Math.max(lo, Math.min(hi, v));
  const between = (v: number, d: number, lo: number, hi: number) => (Number.isFinite(v) ? clamp(lo, hi, v) : d);

  for (const st of c.steps) {
    state.selectedShapeIds = st.sel;
    const sel = () => state.shapes.filter((s: any) => st.sel.includes(s.id));
    if (st.mode) { buttons[`cam-mode-${st.mode}`].click!(); continue; }
    if (st.set) {
      for (const s of sel()) if (st.value === null) delete s[st.set]; else s[st.set] = st.value;
      continue;
    }
    if (st.plasmaOp) {
      if (!sel().length || !(PLASMA_OPS as string[]).includes(st.plasmaOp)) continue;
      for (const s of sel()) if (st.plasmaOp === "auto") delete s.plasmaOp; else s.plasmaOp = st.plasmaOp;
      continue;
    }
    const f: any = { ...DEF, ...st.f };
    const field = (k: string) => parseFloat(String(f[k] ?? ""));
    const shp = sel();
    if (!shp.length) continue;
    switch (st.edit) {
      case "depth": { const v = field("depth"); if (Number.isFinite(v)) for (const s of shp) s.millingDepth = v; break; }
      case "finish": {
        const v = field("finish"); if (!Number.isFinite(v)) break;
        const a = clamp(0, 5, v);
        for (const s of shp) if (a > 0) s.finishAllow = a; else delete s.finishAllow;
        break;
      }
      case "tabN": case "tabW": case "tabH": {
        const own = { tabN: "tab_n", tabW: "tab_w", tabH: "tab_h" }[st.edit];
        if (!Number.isFinite(field(own))) break;
        const nOf = (k: string, d: number) => { const v = field(k); return Number.isFinite(v) && v >= 0 ? v : d; };
        const n = Math.round(nOf("tab_n", 0)), l = nOf("tab_w", 5), h = nOf("tab_h", 1.5);
        for (const s of shp) {
          s.tabLen = l; s.tabH = h;
          if (st.edit === "tabN") { s.tabN = n; s.tabMode = "auto"; } else if (s.tabMode !== "manual") s.tabN = n;
        }
        break;
      }
      case "tabMode": {
        for (const s of shp) {
          if (f.tab_mode === "manual" && s.tabMode !== "manual") s.tabPts = autoFractions(Math.round(Number(s.tabN) || 0));
          s.tabMode = f.tab_mode;
          if (!(Number(s.tabLen) > 0)) { const v = field("tab_w"); s.tabLen = Number.isNaN(v) || v === 0 ? 5 : v; }
          if (!(Number(s.tabH) > 0)) { const v = field("tab_h"); s.tabH = Number.isNaN(v) || v === 0 ? 1.5 : v; }
        }
        break;
      }
      case "millDir": { const v = cleanMillDir(f.mill_dir); for (const s of shp) if (v) s.millDir = v; else delete s.millDir; break; }
      case "start": {
        const m0 = field("start_mm"), mm = m0 > 0 && Number.isFinite(m0) ? clamp(0.05, 500, m0) : 2;
        for (const s of shp) if (f.start_kind === "pocket") s.millStart = "pocket"; else if (f.start_kind === "own") s.millStart = mm; else delete s.millStart;
        break;
      }
      case "lead": {
        const ty = f.lead_type === "line" ? "line" : "arc", n = field("lead_len");
        const l = Number.isFinite(n) && n > 0 ? clamp(LEAD_MIN, LEAD_MAX, n) : LEAD_DEFAULT_LEN;
        for (const s of shp) {
          if (f.lead_in) s.leadIn = true; else delete s.leadIn;
          if (f.lead_out) s.leadOut = true; else delete s.leadOut;
          if (s.leadIn || s.leadOut) { s.leadType = ty; s.leadLen = l; } else { delete s.leadType; delete s.leadLen; }
        }
        break;
      }
      case "tro": {
        const down = field("tro_down");
        for (const s of shp) {
          for (const k of ["tro", "troW", "troStep", "troDown"]) delete s[k];
          if (!f.tro || !troFits(s)) continue;
          s.tro = true;
          s.troW = between(field("tro_w"), TRO_DEFAULT.w, TRO_W_MIN, TRO_W_MAX);
          s.troStep = between(field("tro_step"), TRO_DEFAULT.step, TRO_STEP_MIN, TRO_STEP_MAX);
          if (down > 0) s.troDown = between(down, 1, 0.05, 200);
        }
        break;
      }
      case "flute": {
        for (const s of shp) {
          for (const k of ["flute", "fluteIn", "fluteOut", "fluteStart", "fluteEnd", "fluteEase"]) delete s[k];
          if (!f.flute || !fluteFits(s)) continue;
          s.flute = true;
          s.fluteIn = between(field("flute_in"), FLUTE_DEFAULT.in, 0, 5000);
          s.fluteOut = between(field("flute_out"), FLUTE_DEFAULT.out, 0, 5000);
          s.fluteStart = between(field("flute_start"), FLUTE_DEFAULT.start, 0, 100);
          s.fluteEnd = between(field("flute_end"), FLUTE_DEFAULT.end, 0, 100);
          if (f.flute_linear) s.fluteEase = "linear";
        }
        break;
      }
      case "skin": case "skinH": {
        const h = field("skin_h"), on = f.skin_on && (st.edit !== "skinH" || h > 0);
        const thick = h > 0 ? clamp(SKIN_MIN, SKIN_MAX, h) : SKIN_DEFAULT, feed = field("skin_feed");
        const facts = skinFacts(shp);
        shp.forEach((s: any, i: number) => {
          if (!on || !facts?.[i]?.fits) { for (const k of ["skinH", "skinCut", "skinFeed"]) delete s[k]; return; }
          s.skinH = thick;
          if (f.skin_cut) s.skinCut = true; else delete s.skinCut;
          if (s.skinCut && feed > 0) s.skinFeed = Math.max(SKIN_FEED_MIN, feed); else delete s.skinFeed;
        });
        break;
      }
      default: throw new Error("unknown edit " + st.edit);
    }
  }
  MAIN.state.shapes = state.shapes;
  const made = await cam.generateGcodeFull(state.shapes);
  return { after: state.shapes, log, gcode: made.gcode, warnings: made.warnings, notes: made.notes, none: made.none };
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
    // new ids (random in the app) numbered in order of appearance
    const known = new Set(((c.project as any).shapes as any[]).map(s => s.id));
    let k = 0;
    for (const s of res.after) if (!known.has(s.id)) s.id = `new-${++k}`;
    console.log(`${c.name}: ${res.gcode ? res.gcode.split("\n").length + " lines" : "no G-code (" + res.none + ")"}, ${res.log.length} messages`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/rpanel-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
