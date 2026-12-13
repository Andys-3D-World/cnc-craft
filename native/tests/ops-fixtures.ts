// REFERENCE OF THE "FURTHER OPERATIONS" LIST AND "ASSIGN TOOLS" for the twin test of the native trial app (native/src/opspanel.rs).
// The list lives in src-ui/opsh.rs (shown rows), src-ui/jobw.rs (fields per kind) and src-ui/opsw.rs (reading the rows,
// ✕, ＋, screw, "applies to", assign window) – Leptos, needs the browser. Each case opens a small project like
// gcode-fixtures.ts, then does what the list does: the rows are shown from the app's own extraOps (mill_ops, Rust as
// WebAssembly) like opsh.rs, a step changes some field texts of one row, then the handler of opsw.rs (written out below,
// same rules) reads the rows and writes the operations. Then the G-code (generateGcodeFull) and the shapes are recorded.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/ops-fixtures.ts
// writes native/tests/fixtures/ops-twins.json; `cd native && cargo test --release opspanel` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

type Step = { sel: string[]; for?: string; act?: string; row?: number; set?: Record<string, string | boolean>; screw?: string; assign?: Record<string, string> };
interface OpsCase extends Case { steps: Step[]; toolIds: string[] }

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
const project = (mode: string, shapes: unknown[]) => ({ format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes, machineMode: mode });
const TOOLS = [
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, rampAngle: 3 },
  { id: "a2", name: "Flat 2 mm", type: "endmill", diameter: 2, shankDia: 3.175, flutes: 2, stepZ: 0.5, feedrate: 600, rpm: 20000, plungeFeed: 200 },
  { id: "a3", name: "V 90°", type: "vbit", diameter: 6, angle: 90, tipDia: 0.1, flutes: 1, stepZ: 1, feedrate: 800, rpm: 18000 },
  { id: "a4", name: "Thread M6", type: "threadmill", diameter: 4, flutes: 3, stepZ: 1, feedrate: 300, rpm: 12000, pitch: 1 },
];
const settings = { cnc_craft_tool_library: JSON.stringify(TOOLS), cnc_craft_active_tool_id: "a1" };
const toolIds = TOOLS.map(t => t.id);

const CASES: OpsCase[] = [
  {
    name: "ops-add-chamfer-pocket", lang: "en", settings, toolIds,
    project: project("mill", [poly("r1", rectPts(20, 20, 90, 70), true, "outside", { millingDepth: -6 }), circle("c1", 140, 50, 12, "inside", { millingDepth: -6 })]),
    steps: [
      { sel: ["r1"], act: "add" },
      { sel: ["r1"], act: "change", row: 0, set: { cw: "1.5", tool: "a3", dir: "climb" } },
      { sel: ["r1"], act: "add" },
      { sel: ["r1"], act: "change", row: 1, set: { kind: "pocket" } },
      { sel: ["r1"], act: "change", row: 1, set: { depth: "-1.2", tool: "a2", dir: "conventional" } },
      { sel: ["r1"], act: "change", row: 1, set: { depth: "3" } },
      { sel: ["r1", "c1"], for: "inside", act: "add" },
      { sel: ["r1", "c1"], for: "inside", act: "change", row: 0, set: { cw: "abc", tool: "zz" } },
    ],
  },
  {
    name: "ops-thread-cbore-del", lang: "de", settings, toolIds,
    project: project("mill", [circle("h1", 40, 40, 2.5, "drill", { millingDepth: -10 }), circle("h2", 80, 40, 3, "inside", { millingDepth: -10 }), poly("r1", rectPts(10, 10, 120, 80), true, "outside", { millingDepth: -10 })]),
    steps: [
      { sel: ["h2"], act: "add" },
      { sel: ["h2"], act: "change", row: 0, set: { kind: "thread" } },
      { sel: ["h2"], act: "change", row: 0, set: { td: "6", tp: "1", tn: "2.6", spring: true, left: true, tool: "a4", depth: "-8" } },
      { sel: ["h2"], act: "change", row: 0, set: { tn: "15" } },
      { sel: ["h1"], act: "add" },
      { sel: ["h1"], act: "cbore", row: 0, set: { kind: "cbore" } },
      { sel: ["h1"], act: "screw", row: 0, screw: "M3" },
      { sel: ["h1"], act: "change", row: 0, set: { cd: "7.2" } },
      { sel: ["h1"], act: "screw", row: 0, screw: "" },
      { sel: ["h1"], act: "change", row: 0, set: { kind: "chamfer" } },
      { sel: ["h1"], act: "add" },
      { sel: ["h1"], act: "del", row: 0 },
      { sel: ["h1"], act: "del", row: 0 },
    ],
  },
  {
    name: "ops-assign-tools", lang: "en", settings, toolIds,
    project: project("mill", [
      poly("r1", rectPts(20, 20, 90, 70), true, "outside", { millingDepth: -6, ops: [{ kind: "chamfer", depth: -6, chamferW: 1 }] }),
      poly("p1", rectPts(120, 20, 170, 60), true, "pocket", { millingDepth: -3, toolId: "a1" }),
      circle("c1", 200, 50, 10, "inside", { millingDepth: -4, ops: [{ kind: "pocket", depth: -1, chamferW: 1 }, { kind: "chamfer", depth: -4, chamferW: 0.5, toolId: "a1" }] }),
      { id: "k1", type: "polyline", points: rectPts(10, 100, 40, 130), closed: true, x: 20, y: 200, w: 60, h: 60, rotation: 0, keepOut: true },
    ]),
    steps: [
      { sel: ["r1", "c1"], assign: { chamfer: "a3", outside: "a2" } },
      { sel: [], assign: { pocket: "a2", inside: "", chamfer: "nope" } },
    ],
  },
];

async function runCase(c: OpsCase) {
  const { shapes, cam } = await setupCase(c);
  const { rustOnly } = await import("../../src/wasm/rustNow.ts");
  const { getTools, getTool } = await import("../../src/toolLibrary.ts");
  const { t } = await import("../../src/i18n/i18n.ts");
  const MAIN = await import("../../src/main.ts") as any;
  const extraOps = (s: any): any[] => rustOnly("mill_ops", { ops: s?.ops ?? null }, "mill ops");
  const OP_KINDS = ["outside", "inside", "pocket", "on-line", "vcarve", "drill", "chamfer", "thread", "face", "cbore"];
  const SCREWS: [string, number, number][] = [["M3", 6.5, 3.4], ["M4", 8.0, 4.4], ["M5", 10.0, 5.4], ["M6", 11.0, 6.4], ["M8", 15.0, 8.4], ["M10", 18.0, 10.4], ["M12", 20.0, 12.4]];
  const DIR_KINDS = ["outside", "inside", "pocket", "chamfer"];
  const state: any = { shapes, selectedShapeIds: [] as string[] };
  const log: string[] = [];
  const modeOf = (s: any) => s.millingMode || "outside";
  const usable = (s: any) => s.type !== "image" && !s.keepOut;
  for (const st of c.steps) {
    const ids = new Set(st.sel);
    const sel = state.shapes.filter((s: any) => ids.has(s.id) && usable(s));
    if (st.assign) {
      // opsw.rs open_assign + #as-ok
      const scope = (sel.length ? sel : state.shapes).filter(usable);
      const pick = new Map(Object.entries(st.assign));
      let n = 0;
      const setTool = (o: any, id: string) => { if (id && getTool(id)) o.toolId = id; else delete o.toolId; n++; };
      for (const s of scope) {
        if (pick.has(modeOf(s))) setTool(s, pick.get(modeOf(s))!);
        if (Array.isArray(s.ops)) for (const o of s.ops) if (o && pick.has(String(o.kind))) setTool(o, pick.get(String(o.kind))!);
      }
      log.push(t("ops.assignDone", { n }));
      continue;
    }
    // opsh.rs targets_of
    const fk = st.for ?? "all";
    const only = sel.filter((s: any) => modeOf(s) === fk);
    const tg = fk !== "all" && only.length ? only : sel;
    if (!tg.length) continue;
    const s0 = tg[0];
    const prevAll = extraOps(s0);
    // rows as the page shows them (opsh.rs), then the step's typing
    const tools = getTools().map((x: any) => x.id);
    const shown = prevAll.map((o: any) => {
      const or = (k: string, d: number) => (o[k] ? String(o[k]) : String(d));
      const num = (v: string) => (Number.isFinite(parseFloat(v)) ? v : "");
      return {
        shown: o.kind, kind: o.kind, tool: tools.includes(o.toolId) ? o.toolId : "", depth: num(String(o.depth)), cw: num(String(o.chamferW)),
        td: or("threadD", 0), tp: or("threadPitch", 0), tn: or("threadPasses", 1), cd: num(String(o.cboreD)),
        dir: o.millDir === "climb" || o.millDir === "conventional" ? o.millDir : "", left: !!o.threadLeft, spring: !!o.threadSpring,
      } as any;
    });
    if (st.row !== undefined) Object.assign(shown[st.row], st.set ?? {});
    // opsw.rs read_rows: fields that the shown kind does not have keep their value
    const readRows = () => shown.map((r: any, i: number) => {
      const has = (c: string) => ({ depth: r.shown !== "chamfer", cw: r.shown === "chamfer", td: r.shown === "thread", tp: r.shown === "thread", tn: r.shown === "thread",
        cd: r.shown === "cbore", dir: DIR_KINDS.includes(r.shown), left: r.shown === "thread", spring: r.shown === "thread" } as any)[c];
      const pf = (c: string) => parseFloat(has(c) ? r[c] : "");
      const prev = prevAll[i];
      const p = (k: string) => prev?.[k];
      const kind = r.kind || "chamfer";
      const depth = pf("depth"), cw = pf("cw"), td = pf("td"), tp = pf("tp"), tn = pf("tn"), cd = pf("cd");
      const o: any = { kind, toolId: r.tool || undefined };
      o.depth = Number.isFinite(depth) ? Math.min(0, depth) : p("depth") ?? -1;
      o.chamferW = Number.isFinite(cw) && cw > 0 ? cw : p("chamferW") ?? 1;
      o.millDir = DIR_KINDS.includes(kind) ? ((v: string) => (v === "climb" || v === "conventional" ? v : undefined))(has("dir") ? r.dir : "") : p("millDir");
      if (kind === "thread") {
        o.threadD = Number.isFinite(td) && td >= 0 ? td : p("threadD") ?? 0;
        o.threadLeft = has("left") ? r.left : p("threadLeft") ?? false;
        o.threadPitch = Number.isFinite(tp) && tp >= 0 ? tp : p("threadPitch") ?? 0;
        o.threadPasses = Number.isFinite(tn) && tn >= 1 ? Math.min(10, Math.round(tn)) : p("threadPasses") ?? 1;
        o.threadSpring = has("spring") ? r.spring : p("threadSpring") ?? false;
      }
      if (kind === "cbore") o.cboreD = Number.isFinite(cd) && cd > 0 ? cd : p("cboreD") ?? SCREWS[2][1];
      return o;
    });
    const apply = (ops: any[]) => {
      for (const s of tg) { if (ops.length) s.ops = ops.map(o => Object.assign({}, o)); else delete s.ops; }
    };
    const ops = readRows();
    switch (st.act) {
      case "change": apply(ops); break;
      case "screw": { const x = SCREWS.find(q => q[0] === st.screw); const o = ops[st.row!]; if (x && o) { o.cboreD = x[1]; o.depth = -x[2]; apply(ops); } break; }
      case "cbore": { const o = ops[st.row!]; if (o) { o.cboreD = SCREWS[2][1]; o.depth = -SCREWS[2][2]; } apply(ops); break; }
      case "del": ops.splice(st.row!, 1); apply(ops); break;
      case "add": ops.push({ kind: "chamfer", depth: typeof s0.millingDepth === "number" ? s0.millingDepth : -2, chamferW: 1 }); apply(ops); break;
      default: throw new Error("act " + st.act);
    }
  }
  void OP_KINDS;
  MAIN.state.shapes = state.shapes;
  const made = await cam.generateGcodeFull(state.shapes);
  return { after: JSON.parse(JSON.stringify(state.shapes)), log, gcode: made.gcode };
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
    console.log(`${c.name}: ${res.gcode ? res.gcode.split("\n").length + " lines" : "no G-code"}, ${res.log.length} messages`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/ops-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
