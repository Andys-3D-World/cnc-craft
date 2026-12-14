// REFERENCE OF THE APP for the ridge and moulding windows of the native trial app (native/src/decowin.rs).
// Runs the app's own code in node with the WebAssembly core, like relief-photo-fixtures.ts. The windows themselves are
// Rust/WebAssembly windows of the app (src-ui/decoh.rs: open_ridge, Ridge::ok, open_moulding, Mould) and cannot run in
// node; their steps are written out below line for line (marked "as in decoh.rs …"). Everything they call goes to the
// app's own code: shapeToPaths/isClosedShape/makeRectPoints/createPolyline (shapeTransform.ts), the tool library,
// ridge_check / mould_check / gc_wrap (the WebAssembly core, like rustNow in the window), spindleCode and the saved file
// postedText(withPost(gcode)).
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/deco-fixtures.ts
// writes native/tests/fixtures/deco-twins.json; `cd native && cargo test --release deco` compares.
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

type Settings = Record<string, string>;
interface Case { kind: "ridge" | "mould"; name: string; lang: string; settings: Settings; shapes: any[]; sel: number[]; stored?: Record<string, unknown> }

const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, fluteLen: 4 },
  { id: "b3", name: "Ball 3 mm", type: "ball", diameter: 3, shankDia: 3.175, flutes: 2, stepZ: 0.8, feedrate: 1200, rpm: 18000, wearOffset: 0.05 },
  { id: "t1", name: "Taper 1° R0.25", type: "taper", diameter: 3.175, angle: 1, tipDia: 0.5, flutes: 2, stepZ: 0.5, feedrate: 900, rpm: 20000, plungeFeed: 250 },
  { id: "v6", name: "V 60° Ø6", type: "vbit", diameter: 6, angle: 60, tipDia: 0.2, flutes: 1, stepZ: 0.4, feedrate: 900, rpm: 18000 },
  { id: "v9", name: "V 90° Ø12", type: "vbit", diameter: 12, angle: 90, tipDia: 0, flutes: 2, feedrate: 1000 },
  { id: "n4", name: "Bullnose 4 R1", type: "bullnose", diameter: 4, cornerR: 1, flutes: 2, stepZ: 1, feedrate: 1100, rpm: 0, plungeFeed: null },
]);
const lib: Settings = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" };

// shapes in world pixels (MM_TO_PIXEL = 2)
let nid = 0;
const poly = (pts: [number, number][], closed: boolean, extra: Record<string, unknown> = {}) => {
  const points = pts.map(([x, y]) => ({ x: x * 2, y: y * 2 }));
  const xs = points.map(p => p.x), ys = points.map(p => p.y);
  return { id: "s" + ++nid, type: "polyline", points, closed, x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys), rotation: 0, millingMode: closed ? "outside" : "on-line", millingDepth: -2, ...extra };
};
const rect = (x: number, y: number, w: number, h: number, extra: Record<string, unknown> = {}) =>
  ({ id: "s" + ++nid, type: "rect", x: x * 2, y: y * 2, w: w * 2, h: h * 2, rotation: 0, millingMode: "outside", millingDepth: -2, ...extra });
const circle = (cx: number, cy: number, r: number, extra: Record<string, unknown> = {}) =>
  ({ id: "s" + ++nid, type: "circle", x: cx * 2, y: cy * 2, w: r * 2, h: r * 2, rotation: 0, millingMode: "outside", millingDepth: -2, ...extra });
const letterO = () => [circle(30, 30, 12, { groupId: "gO" }), circle(30, 30, 6, { groupId: "gO" })];
const letterL = () => poly([[50, 18], [56, 18], [56, 36], [66, 36], [66, 42], [50, 42]], true, { ops: [{ kind: "pocket", toolId: "a1", depth: -1, ridge: true }, { kind: "profile", toolId: "a1" }], flute: 2, tro: { on: true } });

const CASES: Case[] = [
  { kind: "ridge", name: "ridge-o-l-en", lang: "en", settings: lib, shapes: [rect(0, 0, 5, 5), ...letterO(), letterL()], sel: [1, 2, 3] },
  { kind: "ridge", name: "ridge-no-ground-de", lang: "de", settings: lib, shapes: [...letterO(), letterL(), poly([[0, 0], [10, 10]], false)], sel: [0, 1, 2, 3],
    stored: { v: "v9", e: "n4", max: 1.5, ground: false, margin: 3, radius: 0 } },
  { kind: "ridge", name: "ridge-margin-corner-fr", lang: "fr", settings: lib, shapes: [letterL(), rect(80, 10, 30, 4)], sel: [0, 1],
    stored: { v: "v6", e: "a1", max: 60, ground: true, margin: 2, radius: 40 } },
  { kind: "ridge", name: "ridge-bad-stored-pl", lang: "pl", settings: lib, shapes: [...letterO()], sel: [0, 1],
    stored: { v: "nope", e: 7, max: "x", ground: 1, margin: 12.5, radius: 2 } },
  { kind: "mould", name: "mould-ogee-rect-en", lang: "en", settings: lib, shapes: [rect(10, 10, 12, 8)], sel: [0], stored: { width: 6, height: 3 } },
  { kind: "mould", name: "mould-cove-open-de", lang: "de", settings: { ...lib, cnc_craft_spindle_invert: "1" },
    shapes: [poly([[0, 0], [30, 0], [30, 20], [10, 25]], false)], sel: [0], stored: { kind: "cove", side: "-1", width: 6, height: 4, tool: "b3", over: 0.4, rough: 1, down: 1.2, allow: 0.2 } },
  { kind: "mould", name: "mould-bead-inside-taper-linuxcnc", lang: "en", settings: { ...lib, cnc_craft_post: JSON.stringify({ id: "linuxcnc", inch: false, toolTable: true }) },
    shapes: [circle(40, 40, 6)], sel: [0], stored: { kind: "bead", side: "-1", width: 5, height: 2, tool: "t1", over: 0, rough: 0, down: 0, allow: 0 } },
  { kind: "mould", name: "mould-steps-flute-mach3-inch", lang: "it", settings: { ...lib, cnc_craft_post: JSON.stringify({ id: "mach3", inch: true, toolTable: false }) },
    shapes: [poly([[0, 0], [25, 0]], false), rect(0, 10, 20, 10)], sel: [0, 1], stored: { kind: "steps", side: "1", width: 4, height: 5, tool: "a1", over: 1, rough: 1.5, down: 2, allow: 0.5 } },
  { kind: "mould", name: "mould-chamfer-bullnose-bad-stored", lang: "nl", settings: lib, shapes: [rect(5, 5, 20, 12)], sel: [0],
    stored: { kind: "zigzag", side: 2, width: 3, height: 1.5, tool: "n4", over: "a", rough: 0.6, down: 0.5, allow: 9 } },
];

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
      if (url === SRC + "main.ts") return { format: "module", shortCircuit: true, source: "export const state = { shapes: [] };" };
      if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
      if (url.endsWith(".ts") && url.includes("/src/")) {
        const source = ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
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
  const any = (): any => new Proxy(function () {}, { get: (_t, k) => (k === Symbol.toPrimitive ? () => "" : k === "then" ? undefined : any()), apply: () => any(), construct: () => any(), set: () => true });
  g.document = new Proxy({}, { get: (_t, k) => (k === "getElementById" ? () => null : k === "querySelector" ? () => null : k === "querySelectorAll" ? () => [] : any()) });
  g.__TAURI_INTERNALS__ = { transformCallback: () => 1, invoke: async () => 1 };
  g.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };

  const RN = await import("../../src/wasm/rustNow.ts");
  if (!await RN.loadRustNow(readFileSync(new URL("../../public/wasm/cnc_core.wasm", import.meta.url)))) throw new Error("public/wasm/cnc_core.wasm missing – node scripts/buildWasm.mjs");
  const i18n = await import("../../src/i18n/i18n.ts");
  i18n.initI18n();
  const MM = await import("../../src/machineMode.ts");
  MM.initMachineMode();
  MM.setMachineMode("mill");
  (await import("../../src/post/postSetting.ts")).loadPostSetting();
  const TL = await import("../../src/toolLibrary.ts"); TL.initToolLibrary();
  const PE = await import("../../src/post/postExport.ts");
  const ST = await import("../../src/shapeTransform.ts");
  const { spindleCode } = await import("../../src/spindleDir.ts");
  const { wrapProgram, WRAP_TEXTS } = await import("../../src/gcWrap.ts");
  const toolsNow = TL.getTools().map(t => JSON.parse(JSON.stringify(t)));
  const shapes = JSON.parse(JSON.stringify(c.shapes));
  const MMP = ST.MM_TO_PIXEL;

  // as in selection (decoh.rs): selected shapes in the order of the drawing, as lines in mm
  const ids = new Set(c.sel.map(i => shapes[i].id));
  const selection: { s: any; pts: { x: number; y: number }[]; closed: boolean }[] = [];
  for (const s of shapes) {
    if (!ids.has(s.id) || s.type === "image" || s.keepOut) continue;
    for (const p of ST.shapeToPaths(s)) {
      if (!(p.pts.length > 1)) continue;
      selection.push({ s, pts: p.pts.map((q: any) => ({ x: q.x / MMP, y: q.y / MMP })), closed: p.closed ? ST.isClosedShape(s) : p.closed });
    }
  }
  // as in dialog (decoh.rs): stored values of the same kind (numbers only finite) over the defaults
  const merge = (o: Record<string, any>) => {
    const s: any = c.stored ?? {};
    for (const k of Object.keys(o)) if (typeof s[k] === typeof o[k] && (typeof s[k] !== "number" || Number.isFinite(s[k]))) o[k] = s[k];
    return o;
  };
  const getTool = (id: any) => TL.getTool(id);

  if (c.kind === "ridge") {
    // as in open_ridge
    const its = selection.filter(s => s.closed);
    const all = TL.getTools();
    const vs = all.filter((x: any) => x.type === "vbit" && x.angle > 0), es = all.filter((x: any) => x.type === "endmill" || x.type === "bullnose");
    const loops = its.map(s => s.pts);
    const check = (v: any, mx: any) => RN.rustNow<any>("ridge_check", { loops: structuredClone(loops), o: { angle: v.angle, tipDia: v.tipDia, toolDia: v.diameter, maxDepth: mx } });
    const o = merge({ v: vs[0].id, e: es[0].id, max: 8, ground: true, margin: 8, radius: 5 });
    if (!vs.some((x: any) => x.id === o.v)) o.v = vs[0].id;
    if (!es.some((x: any) => x.id === o.e)) o.e = es[0].id;
    // as in Ridge::ok
    const got = check(getTool(o.v), o.max);
    const p = got.plan, depth = p.depth, z = -+depth.toFixed(3);
    const ground = !!o.ground;
    its.forEach(({ s }, i) => {
      s.millingMode = "on-line"; s.millingDepth = z; s.toolId = o.v;
      delete s.flute; delete s.tro;
      const rest = Array.isArray(s.ops) ? s.ops.filter((x: any) => x?.ridge !== true) : [];
      if (ground && got.nest[i] % 2 === 1) { rest.push({ kind: "pocket", toolId: o.e, depth: z, ridge: true }); s.ops = rest; }
      else if (rest.length) s.ops = rest;
      else delete s.ops;
    });
    const added: any[] = [];
    if (ground) {
      const pts = loops.flat(), mg = o.margin;
      const x0 = Math.min(...pts.map(q => q.x)) - mg, y0 = Math.min(...pts.map(q => q.y)) - mg, x1 = Math.max(...pts.map(q => q.x)) + mg, y1 = Math.max(...pts.map(q => q.y)) + mg;
      const r = Math.min(Math.min(o.radius, (x1 - x0) / 2), (y1 - y0) / 2) * MMP;
      const bg = ST.createPolyline(ST.makeRectPoints(x0 * MMP, y0 * MMP, x1 * MMP, y1 * MMP, r), true, "pocket");
      bg.millingDepth = z; bg.toolId = o.e; bg.id = "NEW";
      added.push(bg);
    }
    const out = [...added, ...shapes];
    const selIds = [...added.map(s => s.id)];
    for (const { s } of its) if (!selIds.includes(s.id)) selIds.push(s.id);
    return { tools: toolsNow, o, inr: got.inr, nest: got.nest, plan: p, shapesOut: out, selOut: selIds.map(id => out.findIndex(s => s.id === id)),
      done: i18n.t("deco.ridgeDone", { d: depth.toFixed(2) }) };
  }

  // ---- moulding: as in open_moulding / Mould
  const tl = TL.getTools().filter((x: any) => ["ball", "taper", "endmill", "bullnose"].includes(x.type));
  const first = tl.find((x: any) => x.type === "ball") || tl[0];
  const KINDS = ["chamfer", "cove", "round", "ogee", "steps", "double", "groove", "bead"];
  const o = merge({ kind: "ogee", side: "1", width: 15, height: 8, tool: first.id, over: 0, rough: 0, down: 0, allow: 0.3 });
  if (!KINDS.includes(o.kind)) o.kind = "ogee";
  if (o.side !== "-1") o.side = "1";
  if (!tl.some((x: any) => x.id === o.tool)) o.tool = tl[0].id;
  if (!(o.over > 0) || !(o.rough > 0) || !(o.down > 0)) {
    const x: any = getTool(o.tool), sd = TL.stepDia(x), ball = TL.isBallTip(x);
    o.over = +(sd * (ball ? 0.1 : 0.3)).toFixed(2); o.rough = +(sd * 0.4).toFixed(2); o.down = +(x.stepZ ? x.stepZ : 1).toFixed(2);
  }
  const x: any = getTool(o.tool);
  const job = {
    paths: selection.map(s => ({ pts: s.pts, closed: s.closed })), side: o.side === "-1" ? -1 : 1,
    opts: { kind: o.kind, width: o.width, height: o.height, R: TL.cutDiameter(x) / 2, roughOver: o.rough, finishOver: o.over, stepDown: o.down, allowance: o.allow },
    tool: { type: x.type, diameter: x.diameter, angle: x.angle, tipDia: x.tipDia, cornerR: x.cornerR },
    feed: x.feedrate || 800, plunge: x.plungeFeed ?? TL.DEFAULT_PLUNGE, safeZ: 5,
  };
  const r = RN.rustNow<any>("mould_check", { job });
  const gcodeOf = () => {
    const texts = Object.fromEntries(["deco.gcMould", ...WRAP_TEXTS].map(k => [k, i18n.ascii(i18n.tMm(k))]));
    return wrapProgram({ texts, head: { key: "deco.gcMould", vals: [["w", job.opts.width], ["h", job.opts.height]] }, name: i18n.ascii(String(x.name)), d: x.diameter,
      rpm: Math.round(x.rpm ? x.rpm : 12000), spindle: spindleCode("M3"), lines: r.lines } as any);
  };
  const gcode = gcodeOf();
  const log: string[] = [];
  const file = await PE.postedText(PE.withPost(gcodeOf), s => log.push(s));
  return { tools: toolsNow, o, job: JSON.parse(JSON.stringify(job)), cut: r.cut, air: r.air, lost: r.lost, lineCount: r.lines.length, gcode, file, fileLog: log,
    exts: PE.postExtensions(), fileName: PE.postFileName("moulding.gcode") };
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
    console.log(`${c.name}: ${c.kind === "mould" ? res.gcode.split("\n").length + " lines" : "depth " + res.plan.depth}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/deco-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
