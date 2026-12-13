// REFERENCE OF "SURFACE THE SPOILBOARD" (Extras → surface, mill) for the twin test of the native trial app
// (native/src/facewin.rs). The window lives in src-ui/facingh.rs (WebAssembly, needs the browser); here the same steps
// run headless with the app's own modules: tool choice and saved values (setup), the fields (input / tool / dir), the
// shown hint (refresh: facingPath), and what "Load as job" takes (facing_gcode in Rust via rustNow), the job name, the
// log line and the saved choice. The steps are those of src-ui/facingh.rs line for line.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/facing-fixtures.ts
// writes native/tests/fixtures/facing-twins.json; `cd native && cargo test --release facing` compares.
// Each case runs in its own node process (app modules read their settings once, when they are loaded).
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

type Act = ["input", string, string] | ["tool", string] | ["dir", string];
interface FaceCase extends Case { acts?: Act[]; start?: Record<string, unknown> }

const project = (mode: string, w: number, h: number) => ({ format: "cnc-craft-project", version: 1, bed: { w, h }, shapes: [], machineMode: mode });
const lib = (l: unknown[]) => ({ cnc_craft_tool_library: JSON.stringify(l) });
const tools = [
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400 },
  { id: "a2", name: "Flat 3 mm", type: "endmill", diameter: 3, flutes: 2, stepZ: 0.75, feedrate: 900, rpm: 20000, plungeFeed: 200 },
  { id: "f1", name: "Face mill 25 – Ü", type: "facemill", diameter: 25, flutes: 3, stepZ: 0.3, feedrate: 2500, rpm: 18000, plungeFeed: null },
  { id: "f2", name: "Face mill 40", type: "facemill", diameter: 40, flutes: 4, feedrate: 3000, wearOffset: 0.5 },
  { id: "b1", name: "Bull 10", type: "bullnose", diameter: 10, stepZ: 1.5, feedrate: 1200, rpm: 0 },
];

const CASES: FaceCase[] = [
  { name: "defaults-no-library", lang: "en", settings: {}, project: project("mill", 300, 200) },
  { name: "face-mills", lang: "en", settings: lib(tools), project: project("mill", 400, 300) },
  { name: "endmills-only-de", lang: "de", settings: lib([tools[1], tools[0], tools[4]]), project: project("mill", 300, 300) },
  { name: "saved-choice", lang: "en", settings: { ...lib(tools), cnc_craft_facing: JSON.stringify({ depth: 0.8, over: 45, dir: "y", toolId: "a1" }) }, project: project("mill", 300, 200) },
  { name: "saved-bad", lang: "fr", settings: { ...lib(tools), cnc_craft_facing: JSON.stringify({ depth: -1, over: "x", dir: "z", toolId: "nope" }) }, project: project("mill", 300, 200) },
  { name: "saved-broken", lang: "en", settings: { ...lib(tools), cnc_craft_facing: "{oops" }, project: project("mill", 300, 200) },
  { name: "edits", lang: "en", settings: lib(tools), project: project("mill", 500, 400),
    acts: [["input", "face-depth", "0.2"], ["tool", "a1"], ["input", "face-over", "70"], ["dir", "y"], ["input", "face-x0", "-5"], ["input", "face-w", "120.5"]] },
  { name: "own-step-stays", lang: "en", settings: lib(tools), project: project("mill", 300, 200),
    acts: [["input", "face-stepz", "0.15"], ["tool", "a2"], ["input", "face-depth", "1"]] },
  { name: "invalid", lang: "en", settings: lib(tools), project: project("mill", 300, 200), acts: [["input", "face-w", "0"]] },
  { name: "invalid-text", lang: "en", settings: lib(tools), project: project("mill", 300, 200), acts: [["input", "face-depth", "abc"], ["input", "face-h", "-3"]] },
  { name: "bull-rpm-zero-inverted", lang: "it", settings: { ...lib([tools[4]]), cnc_craft_spindle_invert: "1" }, project: project("mill", 250, 250) },
  { name: "laser-refused", lang: "en", settings: lib(tools), project: project("laser", 300, 200) },
  { name: "both-sides", lang: "en", settings: lib(tools), project: project("mill", 300, 200),
    start: { x0: 10, y0: 20, w: 150, h: 90, thick: 18, height: 17, spoil: false } },
  { name: "both-sides-thin-pl", lang: "pl", settings: lib(tools), project: project("mill", 300, 200),
    start: { x0: 0, y0: 0, w: 80, h: 60, thick: 12, height: 0 }, acts: [["input", "face-depth", "2"]] },
];

async function runCase(c: FaceCase) {
  const { mode, i18n } = await setupCase(c);
  const { t, ascii, tMm } = i18n;
  const logs: string[] = [];
  const log = (s: string) => logs.push(s);
  const { getTools, DEFAULT_PLUNGE, cutDiameter } = await import("../../src/toolLibrary.ts");
  const { spindleCode } = await import("../../src/spindleDir.ts");
  const { facingPath, facingJsonOk } = await import("../../src/facing.ts");
  const { rustNow } = await import("../../src/wasm/rustNow.ts");
  const { bedSizeMm } = await import("../../src/editor/editorState.ts");
  const done = (extra: Record<string, unknown> = {}) => ({ log: logs, ...extra });

  // surface in src-ui/edcmd.rs: mill only, the whole bed
  if (!c.start && mode !== "mill") { log(t("face.spoil.millOnly")); return done(); }
  const b = bedSizeMm();
  const start: any = c.start ?? { x0: 0, y0: 0, w: b.w, h: b.h, thick: 0, height: 0, spoil: true, bed: b };
  // setup()
  const tl = getTools();
  if (!tl.length) { log(t("face.noTool")); return done(); }
  const biggest = (f: (x: any) => boolean) => tl.filter(f).sort((a: any, b: any) => b.diameter - a.diameter)[0];
  const pick = biggest(x => x.type === "facemill") || biggest(x => x.type === "endmill" || x.type === "bullnose") || tl[0] || null;
  const o: any = { depth: 0.5, toolId: pick.id, stepZ: 0, over: 60, dir: "x" };
  Object.assign(o, start);
  try {
    const s = JSON.parse(localStorage.getItem("cnc_craft_facing") || "{}");
    for (const k of ["depth", "over"]) if (+s[k] > 0) o[k] = s[k];
    if (s.dir === "x" || s.dir === "y") o.dir = s.dir;
    if (tl.some((x: any) => x.id === s.toolId)) o.toolId = s.toolId;
  } catch { /* defaults */ }
  const spoil = !!start.spoil;
  const k = (key: string) => (spoil && key.startsWith("face.") ? "face.spoil." + key.slice(5) : key);
  const tool = (): any => tl.find((x: any) => x.id === o.toolId) || tl[0];
  const stepFromTool = () => Math.min(o.depth, +(tool().stepZ || 1).toFixed(2));
  let auto = true;
  o.stepZ = stepFromTool();
  const params = () => {
    const x = tool();
    return { x0: o.x0, y0: o.y0, w: o.w, h: o.h, depth: o.depth, stepZ: o.stepZ || o.depth, toolD: cutDiameter(x), stepOver: o.over / 100,
      feed: x.feedrate || 800, plunge: x.plungeFeed ?? DEFAULT_PLUNGE, safeZ: 5, dir: o.dir,
      bounds: start.bed ? { x0: 0, y0: 0, x1: start.bed.w, y1: start.bed.h } : undefined };
  };
  const fields: [string, string][] = [["face-x0", "x0"], ["face-y0", "y0"], ["face-w", "w"], ["face-h", "h"], ["face-depth", "depth"], ["face-stepz", "stepZ"], ["face-over", "over"]];
  const autoStep = () => { if (auto) o.stepZ = stepFromTool(); };
  for (const a of c.acts ?? []) {
    if (a[0] === "input") {
      const f = fields.find(x => x[0] === a[1])![1];
      const v = parseFloat(a[2]);
      if (Number.isFinite(v) && (v >= 0 || f === "x0" || f === "y0")) o[f] = v;
      if (f === "stepZ") auto = false;
      if (f === "depth") autoStep();
    } else if (a[0] === "tool") { o.toolId = a[1]; autoStep(); } else { o.dir = a[1]; }
  }
  // refresh()
  const p = params();
  const res = facingPath(p as any);
  const min = res.length / Math.max(1, p.feed);
  let info: string;
  if (res.lines.length) {
    info = t(k("face.info"), { n: res.passes, r: res.rows, m: Math.max(1, Math.round(min)) });
    if (o.thick > 0) info += " " + t("face.after", { a: +(o.thick - 2 * o.depth).toFixed(2), b: o.thick });
  } else info = t("face.invalid");
  const warn = o.thick > 0 && o.height > 0 && o.thick - 2 * o.depth < o.height - 1e-6 ? t("face.warnThin", { h: o.height }) : "";
  const off = res.lines.length === 0;
  // load(): the program for one side (facing_gcode in Rust)
  const x = tool(), rpm = x.rpm || 12000;
  const fin = (v: unknown) => typeof v === "number" && Number.isFinite(v);
  let gcode: string | null = null;
  if (facingJsonOk(p as any) && fin(x.diameter) && fin(rpm)) {
    const texts: Record<string, string> = {};
    for (const key of ["face.gcHead", "gc.tool", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.spindleOn", "gc.spinUp", "gc.spindleOff", "gc.park", "gc.end"]) texts[key] = ascii(tMm(key));
    const r = rustNow<any>("facing_gcode", { p, texts, name: ascii(String(x.name)), d: x.diameter, rpm, spindle: spindleCode("M3") });
    gcode = r && (r.g === null || typeof r.g === "string") ? r.g : null;
  }
  return done({
    o: { x0: o.x0, y0: o.y0, w: o.w, h: o.h, depth: o.depth, stepZ: o.stepZ, over: o.over, dir: o.dir, toolId: o.toolId, auto },
    fieldTexts: fields.map(([, f]) => String(+(+o[f]).toFixed(3))),
    toolLabels: tl.map((x: any) => `${x.name} · Ø${x.diameter} · ${t("tl.type." + x.type)}`),
    title: t(k("face.title")), steps: [1, 2, 3, 4].slice(0, spoil ? 3 : 4).map(i => t(k(`face.step${i}`))),
    info, warn, off, gcode,
    jobName: t(k("face.jobName"), { d: o.depth }), loaded: t(k("face.loaded"), { d: o.depth }),
    stored: JSON.stringify({ depth: o.depth, over: o.over, dir: o.dir, toolId: o.toolId }),
  });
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
    console.log(`${c.name}: ${res.gcode ? res.gcode.split("\n").length + " lines" : res.log.join(" / ") || res.info}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/facing-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
