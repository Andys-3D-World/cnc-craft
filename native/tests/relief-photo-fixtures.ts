// REFERENCE OF THE APP for the relief and photo V-carve windows of the native trial app (native/src/reliefcam.rs,
// native/src/photocalc.rs). Runs the app's own code in node with the WebAssembly core, like gcode-fixtures.ts:
// - photo V-carve: resampleGray + the tone steps of src-ui/photow.rs (compute), photoRun (photovcarve.rs), photoGcode of
//   src/ui/photoVcarveDialog.ts and the saved file postedText(withPost(photoGcode)) (gcodeText there)
// - relief: the full grid and the small preview as src-ui/rlfh.rs builds them (buildRelief, resampleGray), the job
//   computePaths3d (src/cam3d.ts) sends to the core (Tauri is replaced by a recorder), and the program of fixed paths:
//   gcode3d (cam3d.ts, with own lines and the VFD on M8), stats3d and the saved file postedText(withPost(gcode3d))
// The steps that live in the Rust windows (photow.rs, rlfh.rs, c3dh.rs job()) cannot run in node; they are written out
// below line for line (marked "as in …").
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/relief-photo-fixtures.ts
// writes native/tests/fixtures/relief-photo-twins.json; `cd native && cargo test --release twin` compares.
// Each case runs in its own node process: several app modules read their settings once, when they are loaded.
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

type Settings = Record<string, string>;
interface Photo { kind: "photo"; name: string; lang: string; settings: Settings; gw: number; gh: number; gray: number[]; o: Record<string, unknown> }
interface ReliefCase {
  kind: "relief"; name: string; lang: string; settings: Settings; pic: string;
  image?: { gw: number; gh: number; gray: number[] }; loops?: { x: number; y: number }[][];
  o: Record<string, unknown>; cam: Record<string, unknown>; paths: { kind: number; layer: number; top: number; pts: number[] }[];
}
type Case = Photo | ReliefCase;

// ------------------------------------------------------------------ tools and settings
const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, rampAngle: 3, fluteLen: 4 },
  { id: "b3", name: "Ball 3 mm", type: "ball", diameter: 3, shankDia: 3.175, flutes: 2, stepZ: 0.8, feedrate: 1200, rpm: 18000, wearOffset: 0.05 },
  { id: "t1", name: "Taper 1° R0.25", type: "taper", diameter: 3.175, angle: 1, tipDia: 0.5, flutes: 2, stepZ: 0.5, feedrate: 900, rpm: 20000, plungeFeed: 250 },
  { id: "v6", name: "V 60° Ø6", type: "vbit", diameter: 6, angle: 60, tipDia: 0.2, flutes: 1, stepZ: 0.4, feedrate: 900, rpm: 18000 },
  { id: "c9", name: "Fase 90°", type: "chamfer", diameter: 8, angle: 90, tipDia: 0, flutes: 2, feedrate: 700, plungeFeed: null },
]);
const lib: Settings = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" };
const extras: Settings = {
  ...lib,
  cnc_craft_spindle_invert: "1",
  cnc_craft_mill_spindle: JSON.stringify({ m8: true, wait: 5 }),
  cnc_craft_gcode_lines: JSON.stringify({ mill: { start: "M7", end: "M9" } }),
};
const rack: Settings = {
  ...lib,
  cnc_craft_machine_profile_mill: JSON.stringify({ id: "m1", name: "Router", kind: "mill", w: 400, h: 300 }),
  cnc_craft_magazine: JSON.stringify({ "m1|Router": { kind: "rack", slots: [] } }),
};

// ------------------------------------------------------------------ fixed pictures (gray 0…255 as toGray gives them, f32)
const f32 = (v: number) => Math.fround(v);
const grayOf = (w: number, h: number, f: (x: number, y: number) => [number, number, number]) => {
  const out: number[] = [];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const [r, g, b] = f(x, y).map(v => Math.max(0, Math.min(255, Math.round(v))));
    out.push(f32(0.299 * r + 0.587 * g + 0.114 * b));
  }
  return out;
};
const face = grayOf(64, 48, (x, y) => { const d = Math.hypot(x - 32, y - 24); return [255 - d * 7, 220 - x * 2, 40 + y * 4]; });
const rings = grayOf(40, 40, (x, y) => { const d = Math.hypot(x - 20, y - 20); return Array(3).fill(128 + 120 * Math.sin(d / 2.2)) as [number, number, number]; });
const bar = grayOf(30, 12, (x, y) => [x * 8 + y, x * 8, 250 - y * 5]);

// fixed 3D paths (kind 0 rough with layers, 1 finish), xyz in mm, Z ≤ 0
const zig = (kind: number, layer: number, top: number, y0: number, n: number, z: (i: number) => number) => {
  const pts: number[] = [];
  for (let i = 0; i < n; i++) pts.push(f32(5 + i * 1.5), f32(y0 + (i % 2) * 0.75), f32(z(i)));
  return { kind, layer, top: f32(top), pts };
};
const paths3 = [
  zig(0, 0, 0, 10, 12, () => -1), zig(0, 0, 0, 14, 10, i => -1 - (i % 3) * 0.001),
  zig(0, 1, -1, 10, 12, () => -2), zig(0, 1, -1, 16, 8, i => -1.5 - i * 0.05),
  zig(1, 0, 0, 10, 20, i => -Math.sin(i / 3) * 1.8 - 0.2), zig(1, 0, 0, 11.5, 20, i => -Math.cos(i / 4) * 0.9 - 1),
  zig(1, 0, 0, 13, 6, () => 0),
];
const finishOnly = paths3.filter(p => p.kind === 1);

// the 3D window's values (c3dh.rs o) for a relief: flat, no margin
const cam = (extra: Record<string, unknown> = {}) => ({
  x0: 10, y0: 12.5, sizeX: 60, sizeY: 45, height: 4.99, thick: 7.99, keep: true, margin: false,
  rough: true, roughTool: "a1", roughDown: 2, roughOver: 2.4, allow: 0.5,
  finish: true, finishTool: "b3", finishOver: 0.3, dir: "x", tol: 0.02, finishDown: 0.8, angle: 45,
  curved: false, flats: false, adaptive: false, slopeMin: 0, slopeMax: 90, ...extra,
});
const reliefO = (extra: Record<string, unknown> = {}) => ({
  w: 60, h: 45, keep: true, depth: 5, invert: false, smooth: 0.3, contrast: 1, gamma: 1, border: 0, fade: 0, fadeTo: "top", base: 3,
  detail: "low", vHeight: 4, vProfile: "round", vWidth: 1.5, vPad: 4, vSmooth: 0, ...extra,
});
const photoO = (extra: Record<string, unknown> = {}) => ({
  toolId: "v6", x0: 10, y0: 10, w: 40, h: 30, spacing: 0.8, maxDepth: 1, stepDown: 0.4, lines: 45, contrast: 1, gamma: 1, invert: false, ...extra,
});
const star = (cx: number, cy: number, r: number) => Array.from({ length: 10 }, (_, i) => {
  const a = (i * Math.PI) / 5, q = i % 2 ? r * 0.45 : r;
  return { x: cx + q * Math.sin(a), y: cy + q * Math.cos(a) };
});
const square = (x: number, y: number, s: number) => [{ x, y }, { x: x + s, y }, { x: x + s, y: y + s }, { x, y: y + s }];

const CASES: Case[] = [
  { kind: "photo", name: "photo-plain-en", lang: "en", settings: lib, gw: 64, gh: 48, gray: face, o: photoO() },
  { kind: "photo", name: "photo-invert-gamma-de", lang: "de", settings: { ...lib, cnc_craft_spindle_invert: "1" }, gw: 64, gh: 48, gray: face,
    o: photoO({ invert: true, gamma: 0.7, contrast: 1.4, lines: 90, spacing: 1.1, maxDepth: 0.6, stepDown: 0.25 }) },
  { kind: "photo", name: "photo-chamfer-linuxcnc", lang: "en", settings: { ...lib, cnc_craft_post: JSON.stringify({ id: "linuxcnc", inch: false, toolTable: true }) },
    gw: 40, gh: 40, gray: rings, o: photoO({ toolId: "c9", w: 25, h: 25, lines: 0, spacing: 1.5, maxDepth: 2, stepDown: 0.7 }) },
  { kind: "photo", name: "photo-mach3-inch-fr", lang: "fr", settings: { ...lib, cnc_craft_post: JSON.stringify({ id: "mach3", inch: true, toolTable: false }) },
    gw: 30, gh: 12, gray: bar, o: photoO({ w: 30, h: 12, lines: 135, x0: -2, y0: 190 }) },
  { kind: "photo", name: "photo-grbl-inch", lang: "en", settings: { ...lib, cnc_craft_post: JSON.stringify({ id: "grbl", inch: true }) },
    gw: 40, gh: 40, gray: rings, o: photoO({ w: 20, h: 20, spacing: 0.5, contrast: 0.2, gamma: 5 }) },
  { kind: "relief", name: "relief-image-en", lang: "en", settings: lib, pic: "face.png", image: { gw: 64, gh: 48, gray: face }, o: reliefO(),
    cam: cam(), paths: paths3 },
  { kind: "relief", name: "relief-image-extras-de", lang: "de", settings: extras, pic: "Gesicht.jpg", image: { gw: 64, gh: 48, gray: face },
    o: reliefO({ invert: true, smooth: 1.2, contrast: 1.6, gamma: 0.8, border: 2, fade: 4, fadeTo: "bottom", detail: "mid", w: 80, h: 60 }),
    cam: cam({ flats: true, adaptive: true, dir: "angle", angle: 30, curved: true, slopeMin: 10, slopeMax: 80, allow: -1 }), paths: paths3 },
  { kind: "relief", name: "relief-linuxcnc-table", lang: "en", settings: { ...extras, cnc_craft_post: JSON.stringify({ id: "linuxcnc", inch: false, toolTable: true }) },
    pic: "rings.png", image: { gw: 40, gh: 40, gray: rings }, o: reliefO({ depth: 2.5, base: 1, detail: "high" }),
    cam: cam({ finishTool: "t1", finishOver: 0.05, dir: "z" }), paths: paths3 },
  { kind: "relief", name: "relief-rack-mach3", lang: "en", settings: { ...rack, cnc_craft_post: JSON.stringify({ id: "mach3", inch: false, toolTable: false }) },
    pic: "bar", image: { gw: 30, gh: 12, gray: bar }, o: reliefO({ w: 30, h: 12, keep: false }), cam: cam({ dir: "spiral" }), paths: paths3 },
  { kind: "relief", name: "relief-rack-mach4-table", lang: "it", settings: { ...rack, cnc_craft_post: JSON.stringify({ id: "mach4", inch: true, toolTable: true }) },
    pic: "bar.png", image: { gw: 30, gh: 12, gray: bar }, o: reliefO({ w: 30, h: 12 }), cam: cam(), paths: paths3 },
  { kind: "relief", name: "relief-finish-only-probe-m6", lang: "nl", settings: { ...lib, cnc_craft_probe: JSON.stringify({ tcM6: 1 }) },
    pic: "rings.png", image: { gw: 40, gh: 40, gray: rings }, o: reliefO({ detail: "low" }),
    cam: cam({ rough: false, finishTool: "t1", dir: "xy", finishDown: 1.5 }), paths: finishOnly },
  { kind: "relief", name: "relief-vector-pl", lang: "pl", settings: lib, pic: "Relief",
    loops: [star(40, 30, 15), square(60, 20, 12), square(63, 23, 6).reverse()], o: reliefO({ vProfile: "dome", vWidth: 3, vSmooth: 0.5, vPad: 5, vHeight: 3 }),
    cam: cam({ x0: 20, y0: 10, finishTool: "a1", rough: false }), paths: finishOnly },
  { kind: "relief", name: "relief-vector-slope", lang: "es", settings: lib, pic: "Relief", loops: [square(0, 0, 20)], o: reliefO({ vProfile: "slope", vWidth: 0, vPad: 2 }),
    cam: cam({ finish: false }), paths: paths3.filter(p => p.kind === 0) },
];

// ------------------------------------------------------------------ one case in this process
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
        let source = ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
        if (url.endsWith("/src/ui/machineWizard.ts")) source += "\nexport function __setSaved(m) { saved = m; }\n";
        // photoGcode is local to the dialog: the same function, exported for the reference
        if (url.endsWith("/src/ui/photoVcarveDialog.ts")) source += "\nexport { photoGcode as __photoGcode };\n";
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
  // Tauri: record the job computePaths3d sends (JSON, as over the bridge), answer "no paths"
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
  const raw = store.get("cnc_craft_machine_profile_mill");
  if (raw) { const d = JSON.parse(raw); (await import("../../src/ui/machineWizard.ts") as any).__setSaved({ ...d, id: String(d.id || ""), name: String(d.name || "") }); }
  const PE = await import("../../src/post/postExport.ts");
  const { resampleGray } = await import("../../src/relief/imageRelief.ts");
  const fileOf = async (make: () => string) => {
    const log: string[] = [];
    const file = await PE.postedText(PE.withPost(make), s => log.push(s));
    return { file, fileLog: log, exts: PE.postExtensions() };
  };
  const toolsNow = TL.getTools().map(t => JSON.parse(JSON.stringify(t)));

  if (c.kind === "photo") {
    const o = c.o as any;
    const tool = TL.getTools().find(t => t.id === o.toolId)!;
    // as in compute (src-ui/photow.rs): the picture on the grid of the lines, then the tone steps
    const cell = Math.max(0.1, o.spacing / 2);
    const nx = Math.max(2, Math.min(1500, Math.round(o.w / cell))), ny = Math.max(2, Math.min(1500, Math.round(o.h / cell)));
    const gr = resampleGray(new Float32Array(c.gray), c.gw, c.gh, nx, ny);
    for (let i = 0; i < gr.length; i++) {
      let v = 1 - gr[i] / 255;
      if (o.invert) v = 1 - v;
      v = Math.max(0, Math.min(1, (v - 0.5) * o.contrast + 0.5));
      gr[i] = o.gamma === 1 ? v : Math.pow(v, o.gamma);
    }
    // as in opts (photow.rs)
    const p = { x0: o.x0, y0: o.y0, w: o.w, h: o.h, spacing: o.spacing, angle: tool.angle, tipDia: tool.tipDia, toolDia: tool.diameter, maxDepth: o.maxDepth, stepDown: o.stepDown, lines: o.lines };
    const { photoRun } = await import("../../src/photoVcarve.ts");
    const r = photoRun(gr, nx, ny, p as any, tool.feedrate || 800, tool.plungeFeed ?? TL.DEFAULT_PLUNGE, 5);
    const { f32Hash } = await import("../../src/relief/reliefRust.ts");
    const D = await import("../../src/ui/photoVcarveDialog.ts") as any;
    const gcode: string = D.__photoGcode(r, p, tool);
    const base = c.name.replace(/\.[^.]+$/, "");
    return { tools: toolsNow, nx, ny, g: f32Hash(gr), segs: r.plan.segs.length, deepest: r.plan.deepest, clipped: r.plan.clipped, lines: r.plan.lines,
      cut: r.cut, air: r.air, width: r.width, gcode, ...await fileOf(() => D.__photoGcode(r, p, tool)), fileName: PE.postFileName(`${base}-v.gcode`) };
  }

  // ---- relief: as in rlfh.rs (relief_from_image, image_opts / vector_opts, preview, next)
  const { buildRelief } = await import("../../src/relief/reliefBuild.ts");
  const HF = await import("../../src/relief/heightField.ts");
  const { reliefSummary, f32Hash } = await import("../../src/relief/reliefRust.ts");
  const o = c.o as any;
  const cells = ({ low: 300, mid: 600, high: 1000 } as any)[o.detail];
  const imageOpts = (long: number) => {
    const { nx, ny } = HF.gridFor(o.w, o.h, long);
    return { w: o.w, h: o.h, nx, ny, depth: o.depth, invert: o.invert, smooth: o.smooth, contrast: o.contrast, gamma: o.gamma, border: o.border, fade: o.fade, fadeTo: o.fadeTo };
  };
  const vectorOpts = (long: number) => ({ height: o.vHeight, profile: o.vProfile, width: o.vWidth, pad: o.vPad, smooth: o.vSmooth, long });
  let full, preview;
  if (c.image) {
    const { gw: w, gh: h } = c.image;
    const gray = new Float32Array(c.image.gray.length);
    for (let i = 0; i < gray.length; i++) gray[i] = c.image.gray[i] / 255;
    const k = Math.min(1, 480 / Math.max(w, h));
    const pw = Math.max(2, Math.round(w * k)), ph = Math.max(2, Math.round(h * k));
    const small = resampleGray(gray, w, h, pw, ph);
    preview = buildRelief({ kind: "image", gray: small, sw: pw, sh: ph, opts: imageOpts(240) as any });
    full = buildRelief({ kind: "image", gray, sw: w, sh: h, opts: imageOpts(cells) as any });
  } else {
    preview = buildRelief({ kind: "vector", loops: c.loops!, opts: vectorOpts(240) as any });
    full = buildRelief({ kind: "vector", loops: c.loops!, opts: vectorOpts(cells) as any });
  }
  const thick = +(HF.fieldRange(full!.field) + o.base).toFixed(2);
  const sum = (r: any) => r && { ...reliefSummary(r), range: HF.fieldRange(r.field) };
  // the 3D window: job() of c3dh.rs (flat), then computePaths3d (cam3d.ts) – the recorder keeps what goes to the core
  const v = c.cam as any;
  const tool = (id: string) => TL.getTools().find(t => t.id === id) ?? null;
  const op = (on: string, id: string, down: string, over: string, allow: number) => {
    const more: Record<string, unknown> = {};
    if (on === "rough" && v.flats) more.flats = true;
    if (on === "rough" && v.adaptive) more.adaptive = true;
    if (on === "finish" && (v.slopeMin > 0 || v.slopeMax < 90)) { more.slopeMin = v.slopeMin; more.slopeMax = v.slopeMax; }
    if (on === "finish") { if (v.curved) more.curved = true; if (v.dir === "angle") more.angle = v.angle; }
    const tl = tool(v[id]);
    return v[on] && tl ? { tool: tl, stepDown: v[down], stepOver: v[over], allowance: allow, dir: v.dir, tolerance: v.tol, more } : null;
  };
  const job = {
    more: {}, engrave: null, place: { x0: v.x0, y0: v.y0, sizeX: v.sizeX, sizeY: v.sizeY, height: v.height }, margin: v.margin,
    rough: op("rough", "roughTool", "roughDown", "roughOver", Math.max(0, v.allow)), finish: op("finish", "finishTool", "finishDown", "finishOver", 0), name: c.pic,
  };
  const C3 = await import("../../src/cam3d.ts");
  await C3.computePaths3d(job as any, () => {});
  const paths = c.paths.map(p => ({ kind: p.kind, layer: p.layer, top: p.top, pts: new Float32Array(p.pts) }));
  const gcode = C3.gcode3d(paths, job as any);
  const base = c.pic.replace(/\.[^.]+$/, "");
  return {
    tools: toolsNow, preview: sum(preview), full: sum(full), thick, x0: full && +full.x0.toFixed(2), y0: full && +full.y0.toFixed(2),
    previewZ: preview && f32Hash(preview.field.z), camJob: sent[0] ?? null, gcode, stats: C3.stats3d(paths, job as any),
    ...await fileOf(() => C3.gcode3d(paths, job as any)), fileName: PE.postFileName(`${base}-3d.gcode`),
  };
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
    console.log(`${c.name}: ${res.gcode.split("\n").length} lines, file ${res.file === null ? "refused" : res.file === res.gcode ? "= G-code" : "posted"}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/relief-photo-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
