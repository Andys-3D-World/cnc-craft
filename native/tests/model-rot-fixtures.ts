// REFERENCE OF THE APP for 3D milling of a model with the rotary axis (native/src/modelrot.rs): all around ("wrap") and from
// several sides ("index"). Runs the app's own code in node with the WebAssembly core, like model-cam-fixtures.ts: the model on
// the axis (meshForRotary), the height-field jobs sent to cam3d_rotary (Tauri is replaced by a recorder that answers with a
// fixed field), the paths from rotary3d.rs, gcode3d, applyRotary / axesToMachine; from several sides the jobs sent to
// cam3d_compute per side (answered with fixed paths). compute_wrap / compute_index live in the Rust window src-ui/c3dh.rs and
// cannot run in node; they are written out below line for line (marked "as in …").
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/model-rot-fixtures.ts
// writes native/tests/fixtures/model-rot-twins.json; `cd native && cargo test --release model_rot` compares.
// Each case runs in its own node process: several app modules read their settings once, when they are loaded.
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

type Settings = Record<string, string>;
interface Case { name: string; lang: string; settings: Settings; file: string; o: Record<string, unknown> }

const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, rampAngle: 3, fluteLen: 22 },
  { id: "b3", name: "Ball 3 mm", type: "ball", diameter: 3, shankDia: 3.175, flutes: 2, stepZ: 0.8, feedrate: 1200, rpm: 18000, wearOffset: 0.05 },
  { id: "t1", name: "Taper 1° R0.25", type: "taper", diameter: 3.175, angle: 1, tipDia: 0.5, flutes: 2, stepZ: 0.5, feedrate: 900, rpm: 20000, plungeFeed: 250 },
]);
const lib: Settings = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" };
const f32 = (v: number) => Math.fround(v);

// the model: a box 34 × 14 × 10 with a roof on top (triangles, 9 values each)
function model(): number[] {
  const out: number[] = [];
  const box = (x0: number, y0: number, z0: number, x1: number, y1: number, z1: number) => {
    const p = (i: number) => [i & 1 ? x1 : x0, i & 2 ? y1 : y0, i & 4 ? z1 : z0];
    for (const q of [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]])
      for (const t of [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]) for (const k of t) out.push(...p(k));
  };
  box(0, 0, 0, 34, 14, 10);
  out.push(0, 0, 10, 34, 0, 10, 34, 7, 15, 0, 0, 10, 34, 7, 15, 0, 7, 15, 0, 7, 15, 34, 7, 15, 34, 14, 10, 0, 7, 15, 34, 14, 10, 0, 14, 10);
  return out.map(f32);
}
// a height field like the one modelrot.rs's test makes (r − 1.5 − 0…2.5 mm)
const fakeField = (n: number, r: number, k: number) => Float32Array.from({ length: n }, (_, i) => r - 1.5 - ((i * 7 + k * 3) % 11) * 0.25);
// paths of one side (local, as cam3d_compute answers)
const zig = (kind: number, layer: number, top: number, y0: number, n: number, z: (i: number) => number) => {
  const pts: number[] = [];
  for (let i = 0; i < n; i++) pts.push(f32(1 + i * 2.5), f32(y0 + (i % 2) * 0.75), f32(z(i)));
  return { kind, layer, top: f32(top), pts };
};
const sidePaths = (s: number) => [zig(0, 0, 0, -4 + s, 8, i => -1 - i * 0.1), zig(0, 1, -1, -3 + s, 6, () => -2.5), zig(1, 0, 0, -2 + s, 10, i => -0.5 - Math.sin(i + s) * 0.3)];
function encode(paths: { kind: number; layer: number; top: number; pts: number[] }[]): ArrayBuffer {
  const size = 4 + paths.reduce((a, p) => a + 16 + p.pts.length * 4, 0);
  const dv = new DataView(new ArrayBuffer(size));
  dv.setUint32(0, paths.length, true);
  let o = 4;
  for (const p of paths) {
    dv.setUint32(o, p.kind, true); dv.setUint32(o + 4, p.layer, true); dv.setFloat32(o + 8, p.top, true); dv.setUint32(o + 12, p.pts.length / 3, true);
    o += 16;
    for (const v of p.pts) { dv.setFloat32(o, v, true); o += 4; }
  }
  return dv.buffer;
}

const o = (extra: Record<string, unknown> = {}) => ({
  x0: 10, y0: 10, sizeX: 34, sizeY: 14, height: 15, thick: 17, keep: true, margin: true, rough: true, roughTool: "a1", roughDown: 2, roughOver: 2.4,
  allow: 0.5, finish: true, finishTool: "b3", finishOver: 0.6, dir: "x", tol: 0.02, finishDown: 0.8, rmode: "wrap", raxis: 0, rlen: 34, rcore: 6, rsides: 2,
  rdir: "x", angle: 45, curved: false, flats: false, facesOn: false, fang: 12, fmore: 0, two: false, side: "front", flip: "lr", under: 1, part: 5, tabs: "2",
  tabW: 8, tabH: 3, pinDia: 0, pinDepth: 8, adaptive: false, roughRest: "", slopeMin: 0, slopeMax: 90, finishRest: "", engrave: false, engraveTool: "t1",
  engraveDepth: 0.5, engraveDown: 0.25, ...extra,
});
const rot = (r: Record<string, unknown>) => ({ ...lib, cnc_craft_rotary: JSON.stringify({ on: true, kind: "chuck", ...r }) });
const CASES: Case[] = [
  { name: "wrap-a-en", lang: "en", settings: rot({ axis: "a", diameter: 26 }), file: "house.stl",
    o: o({ flats: true, dir: "angle", roughRest: "b3", rlen: 12, roughOver: 5, roughDown: 4, finishOver: 2.5 }) },
  { name: "wrap-around-y-de", lang: "de", settings: rot({ axis: "y", diameter: 24, along: "y", reverse: true, mmPerRot: 90 }), file: "Haus.stl",
    o: o({ rough: false, rdir: "around", finishTool: "t1", finishOver: 2, finishDown: 3, rlen: 8 }) },
  { name: "wrap-z-axis-fr", lang: "fr", settings: rot({ axis: "a", diameter: 30 }), file: "x.obj", o: o({ raxis: 2, rlen: 6, finish: false, rcore: 0, roughDown: 5, roughOver: 5 }) },
  { name: "index-a-en", lang: "en", settings: rot({ axis: "a", diameter: 40 }), file: "house.stl", o: o({ rmode: "index", rsides: 3, dir: "xy" }) },
  { name: "index-y-rev-it", lang: "it", settings: rot({ axis: "a", diameter: 38, along: "y", reverse: true }), file: "casa.stl",
    o: o({ rmode: "index", rsides: 4, dir: "spiral", rcore: 10, finishTool: "t1" }) },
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
  console.warn = () => {};
  const specs: unknown[] = [], jobs: unknown[] = [];
  let fields = 0, sides = 0;
  g.__TAURI_INTERNALS__ = {
    transformCallback: () => 1,
    invoke: async (cmd: string, args: any) => {
      if (cmd === "cam3d_rotary") {
        specs.push(JSON.parse(JSON.stringify(args.job)));
        return fakeField(args.job.nx * args.job.nt, rot0.diameter / 2, fields++).buffer;
      }
      if (cmd === "cam3d_compute") { jobs.push(JSON.parse(JSON.stringify(args.job))); return encode(sidePaths(sides++)); }
      if (cmd === "rotary3d_run") throw new Error("no bridge here");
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
  const C3 = await import("../../src/cam3d.ts");
  const R = await import("../../src/rotary.ts");
  const RW = await import("../../src/rotaryWrap.ts");
  const R3 = await import("../../src/rotary3d.ts");
  const RR = await import("../../src/rotary3dRust.ts");
  const rot0 = R.rotary;
  const v = c.o as any;
  const tool = (id: string) => TL.getTools().find(t => t.id === id) ?? null;
  const pos = new Float32Array(model());
  // as in job() of c3dh.rs, not flat: no extras, only-flat directions become "x"
  const dir = ["angle", "z", "spiral", "radial", "scallop", "pencil"].includes(v.dir) ? "x" : v.dir;
  const op = (on: string, id: string, down: string, over: string, allow: number) => {
    const tl = tool(v[id]);
    return v[on] && tl ? { tool: tl, stepDown: v[down], stepOver: v[over], allowance: allow, dir, tolerance: v.tol, more: {} } : null;
  };
  const j: any = { more: {}, engrave: null, place: { x0: v.x0, y0: v.y0, sizeX: v.sizeX, sizeY: v.sizeY, height: v.height }, margin: v.margin,
    rough: op("rough", "roughTool", "roughDown", "roughOver", Math.max(0, v.allow)), finish: op("finish", "finishTool", "finishDown", "finishOver", 0), name: c.file };
  const r = rot0.diameter / 2;
  const core = Math.max(0, v.rcore / 2);
  const mesh = R3.meshForRotary(pos, v.raxis, Math.max(0.1, v.rlen));
  const res: Record<string, unknown> = { pos: Array.from(pos), maxR: mesh.maxR };
  let gcode: string | null = null, error: string | null = null;
  if (v.rmode === "wrap") {
    // as in compute_wrap of c3dh.rs
    const circ = 2 * Math.PI * r;
    const field = async (o: any, lineGap: number | null, allowance: number) => {
      const t = o.tool;
      const d = t.type === "taper" ? TL.stepDia(t) : TL.cutDiameter(t);
      const rr = d / 2;
      let dx = Math.min(0.5, Math.max(0.1, rr / 4));
      let nt = Math.max(36, Math.ceil(circ / Math.max(0.05, lineGap ?? dx)));
      let nx = Math.ceil(v.rlen / dx) + 1;
      while (nx * nt > 4e6) { if (lineGap === null) nt = Math.ceil(nt * 0.8); dx *= 1.25; nx = Math.ceil(v.rlen / dx) + 1; }
      dx = v.rlen / (nx - 1);
      const h = await C3.computeRotaryField({ ...C3.cutterShape(t), allowance, x0: 0, dx, nx, nt, core }, () => {});
      return { x0: 0, dx, nx, nt, h };
    };
    const fh = (f: any) => ({ x0: f.x0, dx: f.dx, nx: f.nx, nt: f.nt });
    const head: any = { kind: "wrap", r };
    const data: Float32Array[] = [];
    if (j.rough) {
      const gap = Math.min(j.rough.stepOver, 0.9 * TL.cutDiameter(j.rough.tool) / 2);
      const f = await field(j.rough, gap, j.rough.allowance);
      head.rough = { ...fh(f), stepDown: j.rough.stepDown, core, tol: 0.01 };
      data.push(f.h);
    }
    if (j.finish) {
      const gap = v.rdir === "x" ? j.finish.stepOver : null;
      const f = await field(j.finish, gap, 0);
      head.finish = { ...fh(f), dir: v.rdir, stepOver: j.finish.stepOver, tol: j.finish.tolerance, levelStep: j.rough ? 0 : j.finish.stepDown };
      data.push(f.h);
    }
    const rr = await RR.rotaryRun(head, ...data);
    const made = RR.pathsFromRaw(rr);
    const flat = C3.gcode3d(made, j, { rotary: "wrap" });
    const out = R.applyRotary(flat, rot0, "internal");
    if ("error" in out) error = out.error; else gcode = out.gcode;
    Object.assign(res, { specs, head: JSON.parse(JSON.stringify(head)), n: made.length });
  } else {
    // as in compute_index of c3dh.rs
    const n = Math.round(v.rsides);
    const degs = Array.from({ length: n }, (_, k) => (k * 360) / n);
    const turned = RR.turnedFromRaw(await RR.rotaryRun({ kind: "rotate", degs }, mesh.tris));
    const rough: any[] = [], fin: any[] = [];
    for (let k = 0; k < degs.length; k++) {
      const a = degs[k], p = turned[k];
      const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
      for (let i = 0; i < p.length; i += 3) for (let q = 0; q < 3; q++) { lo[q] = Math.min(lo[q], p[i + q]); hi[q] = Math.max(hi[q], p[i + q]); }
      const top = hi[2];
      if (top <= core) continue;
      const side = { ...j, margin: true, place: { x0: lo[0], y0: lo[1], sizeX: hi[0] - lo[0], sizeY: hi[1] - lo[1], height: top - lo[2] },
        stockTop: Math.max(0, r - top), floor: Math.min(-0.01, core - top), bounds: [0, -r, v.rlen, r] };
      const got = await C3.computePaths3d(side, () => {});
      const dz = top - r;
      for (const q of got) {
        for (let i = 2; i < q.pts.length; i += 3) q.pts[i] += dz;
        q.top = q.top + dz;
        q.a = rot0.reverse && a ? -a : a;
        (q.kind === 0 ? rough : fin).push(q);
      }
    }
    let gc = C3.gcode3d([...rough, ...fin], j, { rotary: "index" });
    if (rot0.along === "y") gc = RW.axesToMachine(gc.split("\n")).join("\n");
    gcode = gc;
    Object.assign(res, { jobs, sidePaths: Array.from({ length: sides }, (_, s) => sidePaths(s)) });
  }
  return { ...res, gcode, error };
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
    console.log(`${c.name}: ${res.gcode ? res.gcode.split("\n").length + " lines" : "refused: " + res.error}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/model-rot-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
