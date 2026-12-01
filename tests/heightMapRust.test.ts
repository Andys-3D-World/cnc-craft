import "./rustGen.ts"; // loads the WebAssembly (the height map is applied only in Rust)
// Height map: applied only in Rust (src-tauri/src/heightmap.rs; compensate in src/heightMap.ts asks the WebAssembly) – Z
// follows the measured height, moves and arcs are split, unsafe G-code is refused. This test and `cargo test
// same_height_map` check tests/fixtures/heightmap-cases.json.gz (recorded when TypeScript did it too).
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/heightMapRust.test.ts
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

const hm = await import("../src/heightMap.ts");
const file = new URL("./fixtures/heightmap-cases.json.gz", import.meta.url);

type Map = { x0: number; y0: number; dx: number; dy: number; nx: number; ny: number; z: number[] };
const grid = (x0: number, y0: number, dx: number, dy: number, nx: number, ny: number, f: (i: number, j: number) => number): Map =>
  ({ x0, y0, dx, dy, nx, ny, z: Array.from({ length: nx * ny }, (_, k) => f(k % nx, Math.floor(k / nx))) });
const MAPS: Record<string, Map> = {
  flat: grid(0, 0, 10, 10, 3, 3, () => 0),
  tilted: grid(-5, -5, 12.5, 10, 5, 4, (i, j) => 0.01 * i + 0.02 * j),
  bumpy: grid(0, 0, 3, 4, 7, 6, (i, j) => +(0.3 * Math.sin(i * 1.3) * Math.cos(j * 0.7) - 0.05 * i).toFixed(4)),
  fine: grid(2.5, 1.5, 0.6, 0.6, 9, 9, (i, j) => (i - 4) * (j - 4) * 0.002),
  coarse: grid(0, 0, 40, 40, 2, 2, (i, j) => [0, 0.4, -0.3, 0.8][j * 2 + i]),
  odd: grid(-12.34, 7.89, 6.66, 3.33, 4, 5, (i, j) => (i * 7 + j * 3) % 5 * 0.013 - 0.02)
};

// fester Zufall (immer dieselben Programme)
function rng(seed: number) {
  return () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}
const n4 = (v: number) => String(Math.round(v * 10000) / 10000);
function randomProgram(seed: number, count: number, spanX: number, spanY: number): string[] {
  const r = rng(seed);
  const L = ["G21 G90 G17", "G0 Z5", "G0 X0 Y0"];
  let x = 0, y = 0;
  const pick = () => [(r() * 1.2 - 0.1) * spanX, (r() * 1.2 - 0.1) * spanY];
  for (let i = 0; i < count; i++) {
    const k = r();
    if (k < 0.2) { const [px, py] = pick(); L.push(`G0 X${n4(px)} Y${n4(py)}`); x = px; y = py; }
    else if (k < 0.45) { const [px, py] = pick(); L.push(`G1 X${n4(px)} Y${n4(py)} Z${n4(-r() * 3)}${r() < 0.5 ? " F" + Math.round(200 + r() * 1500) : ""}`); x = px; y = py; }
    else if (k < 0.55) L.push(`G1 Z${n4(-r() * 2)}${r() < 0.3 ? " F" + n4(100 + r() * 50) : ""}`);
    else if (k < 0.75) {
      // Bogen mit I/J: Mittelpunkt neben der Lage, Ende auf demselben Kreis
      const cx = x + (r() - 0.5) * 20, cy = y + (r() - 0.5) * 20, rad = Math.hypot(x - cx, y - cy), a = r() * 2 * Math.PI;
      const ex = cx + rad * Math.cos(a), ey = cy + rad * Math.sin(a);
      L.push(`${r() < 0.5 ? "G2" : "G3"} X${n4(ex)} Y${n4(ey)}${r() < 0.3 ? " Z" + n4(-r() * 2) : ""} I${n4(cx - x)} J${n4(cy - y)}`);
      x = +n4(ex); y = +n4(ey);
    } else if (k < 0.85) {
      // Bogen mit R (negativ = großer Bogen)
      const [px, py] = pick(), d = Math.hypot(px - x, py - y);
      if (d < 0.01) continue;
      const R = (d / 2 + r() * 10) * (r() < 0.3 ? -1 : 1);
      L.push(`${r() < 0.5 ? "G2" : "G3"} X${n4(px)} Y${n4(py)} R${n4(R)}`);
      x = +n4(px); y = +n4(py);
    } else if (k < 0.9) L.push(r() < 0.5 ? `(step ${i}; note)` : `; just a comment ${i}`);
    else if (k < 0.95) L.push(`M3 S${Math.round(r() * 24000)}`);
    else L.push(`G1X${n4(x + 1)}Y${n4(y)}F${n4(300 + r())}`), x = +n4(x + 1);
  }
  L.push("G0 Z5", "M5", "M30");
  return L;
}

const BASIC = [
  "%", "(Test job) ; header", "G21 G90 G17", "$H", "  $J=G91 X10 F100", "", "G0 Z5", "G0 X0 Y0", "G1 Z-1 F300",
  "G1 X50 Y0 F800", "g1 x50 y30", "G2 X40 Y40 I-10 J0", "G3 X30 Y30 R10", "G1 X0 Y0 Z-2", "G0 Z5", "M5", "M30"
];
const PROGRAMS: [string, string[]][] = [
  ["basic", BASIC],
  ["nothing", []],
  ["only comments", ["(a)", "; b", "   ", "%", "(unclosed", "N10"]],
  ["unknown start", ["G1 X10 Y10 Z-1 F200", "G1 X20 Y10", "G1 Z-2", "G1 X0 Y0"]],
  ["xy before z", ["G0 X5 Y5", "G1 X10 Y5 F100", "G1 Z-1", "G1 X20 Y20", "G1 X5"]],
  ["arc from unknown start", ["G2 X10 Y0 Z0 I5 J0", "G3 X0 Y0 I-5 J0"]],
  ["full circles", ["G0 X20 Y10 Z1", "G1 Z-1 F100", "G2 X20 Y10 I-5 J0", "G3 X20 Y10 I0 J5", "G2 X20 Y10 I3 J4 Z-3"]],
  ["large arc with negative R", ["G0 X0 Y0 Z0", "G2 X10 Y0 R-6", "G3 X0 Y0 R-5.01", "G2 X10 Y0 R5.0000005"]],
  ["helix", ["G0 X15 Y15 Z2", "G1 Z0 F100", ...Array.from({ length: 4 }, (_, i) => `G2 X15 Y15 I4 J0 Z${-0.5 * (i + 1)}`)]],
  ["machine coordinates and homing", ["G0 X5 Y5 Z1", "G53 G0 Z-1", "G0 X10 Y10", "G1 Z-1 F100", "G1 X20 Y20", "G28", "G0 X1 Y1 Z1", "G30 X0", "G1 X3 Y3 Z-1"]],
  ["motion off", ["G0 X0 Y0 Z1", "G80", "X10 Y10", "G1 X5 Y5 Z-1 F100", "X8"]],
  ["several g words", ["G0 G1 X5 Y5 Z0 F100", "G17 G2 X10 Y5 I2.5 J0", "G1 G80 X1 Y1", "G0 X3 Y3", "G90 G1 X4 Y4"]],
  ["only modes and feeds", ["G0 X1 Y1 Z1", "G1", "F500", "S1000", "M3", "G91", "G90", "G1 X2"]],
  ["relative without coordinates", ["G0 X1 Y1 Z1", "G91", "F100", "G90", "G1 X5 Y5"]],
  ["extra words", ["G0 X0 Y0 Z1", "N10 G1 X10 Y10 Z-1 F123.456789 S1000.5 M3", "G1 X20 Y20 T1 M6 P0.00001 Q-0.00002", "G1 X30 Y30 E3.5 D-0 H+4", "G1 X1e3 Y5"]],
  ["odd numbers", ["G0 X.5 Y-.5 Z+1", "G1 X 12 Y 3. Z -1 F 100", "G1 X12.Y3.5", "G1 X-0 Y-0 Z-0", "G01 X2 Y2", "G00 X1 Y1", "G1 X0.00049 Y-0.0004 Z0.0005"]],
  ["comments inside", ["G0 X0 Y0 Z1", "(comment; with G20) G1 X5 Y5 F100", "G1 X6 Y6 ; G20 (x)", "G1 (a) X7 (b) Y7 (c)", "G1 X8 Y8 (unclosed G20", "G1\tX9 Y9"]],
  ["outside the map", ["G0 X-50 Y-50 Z1", "G1 Z-1 F100", "G1 X200 Y-50", "G1 X200 Y200", "G0 X5 Y5", "G1 X-0.4 Y-0.4", "G1 X-0.6 Y0"]],
  ["long line", ["G0 X0 Y0 Z0", "G1 X120 Y95 Z-3 F500", "G1 X0 Y0 Z0"]],
  // nur Eilgänge (ein Stück): ein G1 nach X1e23 teilt das TypeScript in unendlich viele Stücke (Fenster hängt)
  ["huge and endless numbers", ["G0 X0 Y0 Z1", "G0 X99999999999999999999999 Y5", "G0 X1 Y1", "G0 X" + "9".repeat(400) + " Y2", "G1 X" + "9".repeat(400) + " Y3 F100", "G28", "G0 X1 Y1 Z1", "G1 X2 F" + "9".repeat(30)]],
  // a move into a huge coordinate would make endless pieces (the window hung at job start): refused instead
  ["huge line refused", ["G0 X0 Y0 Z1", "G1 Z-1 F100", "G1 X99999999999999999999999 Y5"]],
  ["huge arc refused", ["G0 X0 Y0 Z1", "G1 Z-1 F100", "G2 X0 Y0 I99999999999 J0"]],
  ["long but allowed", ["G0 X0 Y0 Z1", "G1 Z-1 F100", "G1 X20000 Y0", "G1 X0 Y0"]],
  ["inch refused", ["G0 X0 Y0 Z1", "G20", "G1 X1"]],
  ["inch in a comment is fine", ["G0 X0 Y0 Z1", "(G20)", "G1 X1 F100"]],
  ["offset G92 refused", ["G0 X0 Y0 Z1", "G92 X0 Y0"]],
  ["offset G10 refused", ["G10 L2 P1 X0"]],
  ["probe refused", ["G0 X0 Y0 Z1", "G38.2 Z-10 F50"]],
  ["probe G38.5 refused", ["G38.5 Z5 F50"]],
  ["cycle refused", ["G0 X0 Y0 Z5", "G81 X10 Y10 Z-2 R1 F100"]],
  ["cycle G89 refused", ["G89 X1"]],
  ["G80 and G90 are fine", ["G90", "G80", "G0 X1 Y1 Z1"]],
  ["rotary refused", ["G0 X0 Y0 Z1", "G1 A90 F100"]],
  ["rotary C refused", ["C5"]],
  ["relative refused", ["G0 X0 Y0 Z1", "G91", "G1 X10 F100"]],
  ["relative on one line refused", ["G0 X0 Y0 Z1", "G91 G0 X5"]],
  ["other plane refused", ["G0 X0 Y0 Z1", "G18", "G2 X10 Z0 I5 K0"]],
  ["other plane without arc is fine", ["G0 X0 Y0 Z1", "G19", "G1 X10 Y10 Z-1 F100"]],
  ["arc radius too small", ["G0 X0 Y0 Z1", "G2 X10 Y0 R4"]],
  ["arc to itself with R", ["G0 X5 Y5 Z1", "G2 X5 Y5 R3"]],
  ["arc not on the circle", ["G0 X0 Y0 Z1", "G2 X10 Y0 I3 J0"]],
  ["arc without centre", ["G0 X0 Y0 Z1", "G2 X0 Y0"]],
  ["arc close to the circle", ["G0 X0 Y0 Z1", "G2 X10.009 Y0 I5 J0", "G3 X0 Y0 I-5.005 J0"]],
  ["error late in the program", [...BASIC.slice(0, 14), "G91"]],
  // Grenzfälle aus einer Fehlerprüfung: Kommentar zwischen Ziffern, Zeilenende hinter „;“, Bogen knapp neben dem Kreis
  ["comment between digits", ["G0 X0 Y0 Z1", "G1 X1(c)5 Y5 F100", "G1 X(c)7 Y6"]],
  ["line end after a semicolon", ["G0 X0 Y0 Z1", "G1 X1 ;a\r Y7 F100", "G1 X2 ;b\u2028Y8", "G1 X3 ;c ;d"]],
  ["arc just off the circle", ["G0 X0 Y0 Z1", "G2 X10.015 Y0 I5 J0"]]
];
for (let s = 1; s <= 8; s++) PROGRAMS.push([`random ${s}`, randomProgram(s * 7919, 30 + s * 10, 60, 45)]);

test("height map: pinned result for Rust (heightmap-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const run = (lines: string[], m: Map) => {
    try { const c = hm.compensate(lines, { ...m, date: "" }); return { lines: c.lines, origin: c.origin, outside: c.outside }; }
    catch (e) { const k = (e as any).key; assert.equal(typeof k, "string", "unknown failure: " + e); return { error: k, line: (e as any).line }; }
  };
  for (const [name, lines] of PROGRAMS) {
    // jedes Zufallsprogramm auf zwei Karten (die feine Karte macht sehr viele Stücke), die übrigen auf zweien
    const keys = Object.keys(MAPS), s = +(/^random (\d+)$/.exec(name)?.[1] ?? -1);
    const maps = name === "basic" ? keys : s > 0 ? [keys[s % keys.length], keys[(s + 3) % keys.length]] : ["tilted", "bumpy"];
    for (const mk of maps) cases.push({ name: `${name} on ${mk}`, job: { lines, map: MAPS[mk] }, want: run(lines, MAPS[mk]) });
  }
  const errors = new Set(cases.map(c => (c.want as any).error).filter(Boolean));
  for (const k of ["hm.errInch", "hm.errOffset", "hm.errProbe", "hm.errCycle", "hm.errRotary", "hm.errRelative", "hm.errPlane", "hm.errArc", "hm.errTooLong"]) assert.ok(errors.has(k), "no case for " + k);
  assert.ok(cases.length >= 100, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/heightMapRust.test.ts after a wanted change");
});
