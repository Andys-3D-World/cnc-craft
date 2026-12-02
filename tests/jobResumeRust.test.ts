import "./rustGen.ts"; // loads the WebAssembly (resuming is planned only in Rust)
// Resuming a job: TypeScript (src/jobResume.ts) and Rust (src-tauri/src/jobresume.rs) must read the G-code before the
// start line, build the same preamble and find the same jump marks. This test pins the TypeScript answers in
// tests/fixtures/jobresume-cases.json.gz; `cargo test same_job_resume` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/jobResumeRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Pfade ohne Endung und JSON ohne Attribut wie unter Vite (wie in nodeGraph.test.ts)
registerHooks({
  resolve(spec, ctx, next) {
    if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
      const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
      if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
    if (url.endsWith(".ts") && url.includes("/src/")) return {
      format: "module", shortCircuit: true,
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText
    };
    return next(url, ctx);
  }
});
const store = new Map<string, string>();
const G = globalThis as any;
G.localStorage ??= { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
G.window ??= { dispatchEvent() {}, addEventListener() {} };
G.Event ??= class { type: string; constructor(type: string) { this.type = type; } };

const jr = await import("../src/jobResume.ts");
const { jobLines } = await import("../src/jobLines.ts");
const file = new URL("./fixtures/jobresume-cases.json.gz", import.meta.url);

const MILL = [
  "%", "(Job: Platte)", "G21 G90 G17 G54 G94", "T1 M6 (Tool 1: 6 mm flat)", "M3 S12000", "M8", "G0 Z5", "G0 X10 Y10",
  "G1 Z-1 F300", "G1 X50 F800", "G2 X60 Y20 I0 J10", "G1 Y40", "G0 Z5", "(--- Pocket 1 ---)", "G0 X20 Y20", "G1 Z-2 F200",
  "X30", "Y30", "X20", "G0 Z10", "T2 M6", "M3 S9000", "(--- Drill ---)", "G0 X5 Y5", "G1 Z-3 F100", "G0 Z10", "M5", "M9", "M30"
];
const LASER = [
  "G21 G90", "M4 S0", "(--- Text ---)", "G0 X0 Y0", "G1 X10 S800 F1500", "X20 Y5", "G0 X30", "G1 X40 S500", "Y10",
  "M5", "M3 S300", "G1 X5 Y5", "G0 X1 Y1", "X2 Y2", "M5 S0", "M30"
];
const PLASMA = ["G21 G90", "G0 X10 Y10", "M3", "G1 X20 F2000", "M5", "G0 X30 Y5", "M3", "G1 X40", "Y20", "M5", "G0 Z10", "M30"];
const ODD = [
  "G20 G91 G18 G59 G93", "G90 g0 x1 y2 z3 a4", "G91 X1 Y1 Z-1 A1", "G90", "G53 G0 Z0", "X5", "G0 X1 Y1 Z1", "G28", "G1 X3 Y3 F50",
  "G30", "Z2", "G80", "X7 Y7", "G54.1 P2", "G2.5 X1", "M7", "M8", "M9", "M7", "M0", "M1 ()", "M6 (one) (two)", "  M0 (unclosed  ",
  "G0 X99999999999999999999999 Y1", "G1 X.5 Y-.5 Z+.25 F" + "9".repeat(25), "S" + "9".repeat(400), "G1 X1 (Z99) ; Z55", "M3 S1.23456", "G1 Z-0.0004 X2"
];

test("job resume: pinned result for Rust (jobresume-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const build = (name: string, lines: string[], from: number, mode: string, activeWcs = "") => {
    let want: unknown;
    try { want = jr.buildResume(lines, from, mode as any, activeWcs); }
    catch (e) { const k = (e as any).key; assert.equal(typeof k, "string", "unknown failure: " + e); want = { error: k, n: (e as any).n }; }
    cases.push({ name: `build: ${name} from ${from} (${mode}${activeWcs ? " " + activeWcs : ""})`, job: { op: "build", lines, from, mode, activeWcs }, want: JSON.parse(JSON.stringify(want)) });
  };
  const all = (name: string, lines: string[], modes: string[], wcs = ["", "G55"]) => {
    for (let from = 0; from < lines.length; from++) for (const m of modes) for (const w of wcs) build(name, lines, from, m, w);
  };
  all("mill", jobLines(MILL), ["mill", "laser", "plasma", "lathe"]);
  all("mill raw", MILL, ["mill"], [""]);
  all("laser", jobLines(LASER), ["laser", "mill"], ["", "G54"]);
  all("plasma", jobLines(PLASMA), ["plasma", "mill"], [""]);
  all("odd", ODD, ["mill", "laser", "plasma"], ["", "G57"]);
  // Fehler und Grenzen
  build("range below", MILL, -1, "mill");
  build("range at end", MILL, MILL.length, "mill");
  build("empty job", [], 0, "mill");
  build("offset G92", ["G21", "G92 X0 Y0", "G1 X1"], 2, "mill");
  build("offset G10 on start line is fine", ["G21", "G10 L20 P1 X0", "G1 X1"], 1, "mill");
  build("relative left on", ["G21 G90", "G0 X1 Y1", "G91", "G1 X1"], 3, "mill");
  build("relative back to absolute", ["G21 G90", "G0 X1 Y1", "G91", "G1 X1", "G90", "G1 X5"], 5, "mill");
  build("relative with unknown position", ["G91", "G1 X1 Y2 Z3", "G90", "G1 X5"], 3, "mill");
  build("plasma torch still on", ["G21 G90", "M3", "G1 X10 F100", "G1 X20"], 3, "plasma");
  build("first line has G but no axis", ["G21 G90", "G1 X1 Y1 Z-1 F100", "G1 F200"], 2, "laser");
  build("first line rapid laser", ["M4 S700", "G0 X1 Y1", "G0 X5 Y5", "X7"], 3, "laser");
  build("first line with S laser", ["M4 S700", "G1 X1 Y1 F100", "X5 S100"], 2, "laser");
  build("no Z anywhere", ["G21 G90", "G0 X1 Y1", "M3 S100", "G1 X5 F100", "G1 X6"], 4, "mill");
  build("Z above 1 deep only", ["G0 Z0.5", "G1 X1 Z-1 F50", "G1 X2"], 2, "mill");
  build("fractional start line", ["G21 G90", "G0 X1 Y1 Z5", "G1 Z-1 F100", "G1 X5"], 1.5, "mill");
  // Grenzfälle aus einer Fehlerprüfung
  build("offset G10 before the start", ["G21", "G10 L20 P1 X0", "G1 X1", "G1 X2"], 2, "mill");
  build("G2.5 is no motion", ["G0 X0 Y0 Z1", "G1 X1 F100", "G2.5 X3", "X4 Y4"], 3, "mill");
  build("plane G19", ["G19", "G0 X1 Y1 Z1", "G1 X2 F100"], 2, "mill");
  build("G21 after G20", ["G20", "G21", "G0 X1 Y1 Z1", "G1 X2 F100"], 3, "mill");
  build("G94 after G93", ["G93", "G94", "G1 X1 Y1 Z1 F100", "G1 X2"], 3, "mill");
  build("start line with only the A axis", ["G0 X0 Y0 Z1 A0", "G1 X1 F100", "A45"], 2, "mill");
  build("safe height after a Z without number", ["G21 G90", "G0 X1 Y1", "G0 ZZ12", "G1 X5 Z-1 F100", "G1 X6"], 4, "mill");

  // Sprungmarken
  const marks = (name: string, content: string) => cases.push({ name: "marks: " + name, job: { op: "marks", content }, want: jr.resumeMarks(content) });
  marks("mill", MILL.join("\n"));
  marks("mill crlf", MILL.join("\r\n"));
  marks("laser", LASER.join("\n"));
  marks("nothing", "");
  marks("odd lines", [
    "(--- Form 1 ---)", "G1 X1", "(----)", "(-- A --)", "(- one dash -)", "(--- B", "  (---   spaced   ---)  ", "(--- with ; semicolon ---)",
    "(--- tail dashes -------)", "(--- inner -- dashes ---)", "(--- C ---) G1 X2", "G1 X3 (--- not a mark ---)", "%", "; (--- comment ---)",
    "(open", "(a)(b)", "(a) %", "(a) ;x", "(--- " + "x".repeat(120) + " ---)", "(--- ü Ünïcødé 🙂 Form ---)", "\t(--- tab ---)\t", "(---  nbsp  ---)",
    "G1 X4", "(--- last ---)", "\r", "(--- lone\rcr ---)", "G0 X0"
  ].join("\n"));

  assert.ok(cases.length >= 300, "cases: " + cases.length);
  const errors = new Set(cases.map(c => (c.want as any)?.error).filter(Boolean));
  for (const k of ["res.errRange", "res.errOffset", "res.errRelative", "res.errPlasma"]) assert.ok(errors.has(k), "no case for " + k);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/jobResumeRust.test.ts after a wanted change");
});

test("resume: the job's own system wins, else the active one, else none – never a silent G54 (resumeWcs in jobresume.rs)", () => {
  const L = (w: string) => ["G21", ...(w ? [w] : []), "G0 Z5", "G1 X1 Y1 F100", "G1 X2 Y2", "G1 X3 Y3"];
  const head = (w: string, active: string) => jr.buildResume(L(w), w ? 5 : 4, "mill", active).pre.find((l: string) => /^G2[01] G90/.test(l))!;
  assert.match(head("G56", "G55"), / G56 /);
  assert.match(head("", "G55"), / G55 /);
  assert.doesNotMatch(head("", ""), /G5[4-9]/);
});

// Beim Laden eines Jobs geht der Text roh nach Rust (resume_marks_now): dieselben Sprungmarken wie über JSON
test("resume marks from the raw text = from JSON", async () => {
  const { rustNow, rustNowRaw } = await import("../src/wasm/rustNow.ts");
  const big: string[] = ["G21", "G90"];
  for (let k = 0; k < 3000; k++) big.push(`(op.${k % 7} Teil ${k} äö)`, `G0 X${k} Y1`, "G1 Z-1 F100", `G1 X${k + 1}`, "G0 Z5");
  for (const content of ["", "G21\nG90", "(shape 1)\r\nG0 X1\r\n(shape 2)\nG1 X2", big.join("\n"), big.join("\r\n")]) {
    const want = rustNow("job_resume_check", { job: { op: "marks", content } });
    const got = rustNowRaw("resume_marks_now", new TextEncoder().encode(content));
    assert.deepEqual(got, want, `${content.length} chars`);
  }
});
