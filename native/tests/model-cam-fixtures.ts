// REFERENCE OF THE APP for the 3D milling window of a model (native/src/modelcam.rs). Runs the app's own code in node with
// the WebAssembly core, like relief-photo-fixtures.ts: the job computePaths3d (src/cam3d.ts) sends to the core (Tauri is
// replaced by a recorder), the program gcode3d of fixed paths with the job name, and the saved file name postFileName.
// job() and the two-sided steps of compute_inner live in the Rust window src-ui/c3dh.rs and cannot run in node; they are
// written out below line for line (marked "as in …"). The side values (twoside3d.rs, shared Rust) are given fixed.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/model-cam-fixtures.ts
// writes native/tests/fixtures/model-cam-twins.json; `cd native && cargo test --release model_cam` compares.
// Each case runs in its own node process: several app modules read their settings once, when they are loaded.
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

type Settings = Record<string, string>;
interface Side { place: number[]; stockTop: number; floor: number; bounds: number[] }
interface Case {
  name: string; lang: string; settings: Settings; file: string; o: Record<string, unknown>; side?: Side; paths: { kind: number; layer: number; top: number; pts: number[] }[];
  /** picked triangles and lines to engrave (mm) – in the app from the 3D view and the drawing's selection */
  faces?: number[]; lines?: number[][][];
}

const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, rampAngle: 3, fluteLen: 4 },
  { id: "e2", name: "Flat 2 mm", type: "endmill", diameter: 2, flutes: 2, stepZ: 0.5, feedrate: 800, rpm: 20000 },
  { id: "b3", name: "Ball 3 mm", type: "ball", diameter: 3, shankDia: 3.175, flutes: 2, stepZ: 0.8, feedrate: 1200, rpm: 18000, wearOffset: 0.05 },
  { id: "b1", name: "Ball 1 mm", type: "ball", diameter: 1, flutes: 2, stepZ: 0.3, feedrate: 600, rpm: 22000 },
  { id: "t1", name: "Taper 1° R0.25", type: "taper", diameter: 3.175, angle: 1, tipDia: 0.5, flutes: 2, stepZ: 0.5, feedrate: 900, rpm: 20000, plungeFeed: 250 },
]);
const lib: Settings = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" };
const f32 = (v: number) => Math.fround(v);
const zig = (kind: number, layer: number, top: number, y0: number, n: number, z: (i: number) => number) => {
  const pts: number[] = [];
  for (let i = 0; i < n; i++) pts.push(f32(12 + i * 1.5), f32(y0 + (i % 2) * 0.75), f32(z(i)));
  return { kind, layer, top: f32(top), pts };
};
const paths3 = [
  zig(0, 0, 0, 12, 12, () => -1), zig(0, 1, -1, 12, 12, () => -2), zig(0, 1, -1, 16, 8, i => -1.5 - i * 0.05),
  zig(1, 0, 0, 12, 20, i => -Math.sin(i / 3) * 1.8 - 0.2), zig(1, 0, 0, 13.5, 20, i => -Math.cos(i / 4) * 0.9 - 1),
];
// the window's values (o of c3dh.rs) for a model, flat
const o = (extra: Record<string, unknown> = {}) => ({
  x0: 10, y0: 10, sizeX: 30, sizeY: 20, height: 8, thick: 10, keep: true, margin: true, rough: true, roughTool: "a1", roughDown: 2, roughOver: 2.4,
  allow: 0.5, finish: true, finishTool: "b3", finishOver: 0.3, dir: "x", tol: 0.02, finishDown: 0.8, rmode: "flat", angle: 45, curved: false,
  flats: false, facesOn: false, two: false, side: "front", flip: "lr", under: 1, part: 5, tabs: "2", tabW: 8, tabH: 3, pinDia: 0, pinDepth: 8,
  adaptive: false, roughRest: "", slopeMin: 0, slopeMax: 90, finishRest: "", engrave: false, fang: 12, fmore: 0, engraveTool: "t1", engraveDepth: 0.5,
  engraveDown: 0.25, ...extra,
});
const lines = [[[12, 12], [20, 15.5], [25, 12.25]], [[14, 14], [16, 14], [16, 16], [14, 16], [14, 14]]];
const paths3e = [...paths3, zig(2, 0, 0, 14, 6, i => -0.25 - i * 0.03), zig(2, 1, 0, 14, 6, i => -0.5 - i * 0.03)];
const CASES: Case[] = [
  { name: "model-plain-en", lang: "en", settings: lib, file: "part.stl", o: o(), paths: paths3 },
  { name: "model-rest-de", lang: "de", settings: lib, file: "Teil.3mf", paths: paths3,
    o: o({ roughTool: "e2", roughRest: "a1", finishTool: "b1", finishRest: "b3", flats: true, adaptive: true, dir: "angle", angle: 30, curved: true, slopeMin: 5, slopeMax: 85, margin: false }) },
  { name: "model-rest-taper-fr", lang: "fr", settings: lib, file: "x.obj", paths: paths3, o: o({ rough: false, finishTool: "b1", finishRest: "t1", dir: "z", allow: -2 }) },
  { name: "model-two-front", lang: "en", settings: lib, file: "box.stl", paths: paths3, o: o({ two: true }),
    side: { place: [4, 10, 42, 20, 9.5], stockTop: 1, floor: -5.5, bounds: [10, 10, 40, 30] } },
  { name: "model-two-back-it", lang: "it", settings: { ...lib, cnc_craft_post: JSON.stringify({ id: "linuxcnc", inch: false, toolTable: true }) }, file: "box.stl", paths: paths3,
    o: o({ two: true, side: "back", flip: "fb", finishRest: "b3", finishTool: "b1" }), side: { place: [10, 2.25, 30, 35.5, 8.2], stockTop: 0.35, floor: -5.15, bounds: [10, 10, 40, 30] } },
  { name: "model-faces-en", lang: "en", settings: lib, file: "part.stl", paths: paths3, o: o({ facesOn: true, fang: 20, fmore: 1.5, dir: "y" }), faces: [3, 4, 7, 11] },
  { name: "model-engrave-de", lang: "de", settings: lib, file: "Schild.stl", paths: paths3e, lines, o: o({ engrave: true, engraveDepth: 0.4, engraveDown: 0.2 }) },
  { name: "model-engrave-ball-nl", lang: "nl", settings: { ...lib, cnc_craft_spindle_invert: "1" }, file: "sign.stl", paths: paths3e, lines,
    o: o({ rough: false, engrave: true, engraveTool: "b1", engraveDepth: 0.3, engraveDown: 0, finishDown: 1 }) },
  // engraving is off from both sides
  { name: "model-engrave-two-pl", lang: "pl", settings: lib, file: "box.stl", paths: paths3, lines, o: o({ two: true, engrave: true }),
    side: { place: [4, 10, 42, 20, 9.5], stockTop: 1, floor: -5.5, bounds: [10, 10, 40, 30] } },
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
  const sent: unknown[] = [];
  g.__TAURI_INTERNALS__ = {
    transformCallback: () => 1,
    invoke: async (cmd: string, args: any) => {
      if (cmd === "cam3d_compute") { sent.push(JSON.parse(JSON.stringify(args.job))); return new Uint8Array(4).buffer; }
      return 1;
    },
  };
  g.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
  const { loadRustNow } = await import("../../src/wasm/rustNow.ts");
  if (!await loadRustNow(readFileSync(new URL("../../public/wasm/cnc_core.wasm", import.meta.url)))) throw new Error("public/wasm/cnc_core.wasm missing – node scripts/buildWasm.mjs");
  const i18n = await import("../../src/i18n/i18n.ts");
  i18n.initI18n();
  const MM = await import("../../src/machineMode.ts");
  MM.initMachineMode();
  MM.setMachineMode("mill");
  (await import("../../src/post/postSetting.ts")).loadPostSetting();
  const TL = await import("../../src/toolLibrary.ts"); TL.initToolLibrary();
  const PE = await import("../../src/post/postExport.ts");
  const C3 = await import("../../src/cam3d.ts");
  const toolsNow = TL.getTools().map(t => JSON.parse(JSON.stringify(t)));
  const v = c.o as any;
  const tool = (id: string) => TL.getTools().find(t => t.id === id) ?? null;
  // as in two()/job_name() of c3dh.rs
  const two = v.two ? { back: v.side === "back" } : null;
  const jobName = two ? `${c.file} - ${i18n.t(two.back ? "c3d.twoBack" : "c3d.twoFront")}` : c.file;
  // as in job() of c3dh.rs (flat)
  const op = (on: string, id: string, down: string, over: string, allow: number) => {
    const more: Record<string, unknown> = {};
    if (on === "rough" && v.flats) more.flats = true;
    if (on === "rough" && v.adaptive) more.adaptive = true;
    const rest = tool(v[on === "rough" ? "roughRest" : "finishRest"]);
    if (rest) more.rest = C3.cutterShape(rest as any);
    if (on === "finish" && (v.slopeMin > 0 || v.slopeMax < 90)) { more.slopeMin = v.slopeMin; more.slopeMax = v.slopeMax; }
    if (on === "finish") { if (v.curved) more.curved = true; if (v.dir === "angle") more.angle = v.angle; }
    const tl = tool(v[id]);
    return v[on] && tl ? { tool: tl, stepDown: v[down], stepOver: v[over], allowance: allow, dir: v.dir, tolerance: v.tol, more } : null;
  };
  // as in job() of c3dh.rs: picked faces, engraving the drawing's lines (flat, not from both sides)
  const more: Record<string, unknown> = {};
  if (v.facesOn) { more.faces = c.faces ?? []; more.facesMore = +v.fmore; }
  let engrave: unknown = null;
  const et = tool(v.engraveTool);
  if (v.engrave && !two && et) {
    more.engrave = { ...C3.cutterShape(et as any), depth: v.engraveDepth, stepDown: v.engraveDown, tolerance: v.tol, paths: c.lines ?? [] };
    engrave = { tool: et, stepDown: v.engraveDown, stepOver: 0, allowance: v.engraveDepth, dir: "x", tolerance: v.tol, more: {} };
  }
  const job = {
    more, engrave, place: { x0: v.x0, y0: v.y0, sizeX: v.sizeX, sizeY: v.sizeY, height: v.height }, margin: v.margin,
    rough: op("rough", "roughTool", "roughDown", "roughOver", Math.max(0, v.allow)), finish: op("finish", "finishTool", "finishDown", "finishOver", 0), name: jobName,
  };
  // as in compute_inner of c3dh.rs: the side's place, stock and floor; afterwards heights down to the stock top
  const calc = c.side ? { ...job, place: { x0: c.side.place[0], y0: c.side.place[1], sizeX: c.side.place[2], sizeY: c.side.place[3], height: c.side.place[4] },
    stockTop: c.side.stockTop, floor: c.side.floor, bounds: c.side.bounds } : job;
  await C3.computePaths3d(calc as any, () => {});
  const paths = c.paths.map(p => ({ kind: p.kind, layer: p.layer, top: p.top, pts: new Float32Array(p.pts) }));
  if (c.side) for (const p of paths) {
    for (let i = 2; i < p.pts.length; i += 3) p.pts[i] = p.pts[i] - c.side.stockTop;
    p.top = p.top - c.side.stockTop;
  }
  const gcode = C3.gcode3d(paths, job as any);
  const base = c.file.replace(/\.[^.]+$/, "");
  const part = two ? (two.back ? "-2" : "-1") : "";
  return { tools: toolsNow, camJob: sent[0] ?? null, gcode, stats: C3.stats3d(paths, job as any), fileName: PE.postFileName(`${base}-3d${part}.gcode`) };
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
    console.log(`${c.name}: ${res.gcode.split("\n").length} lines, ${res.fileName}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/model-cam-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
