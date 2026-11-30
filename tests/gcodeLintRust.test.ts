// G-code check: TypeScript (src/gcodeLint.ts) and Rust (src-tauri/src/gcodelint.rs) must report the same issues.
// This test pins the TypeScript answers in tests/fixtures/gcodelint-cases.json.gz; `cargo test same_gcode_lint` runs
// the same programs in Rust and compares rule, line and text of every issue.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/gcodeLintRust.test.ts
import "./rustGen.ts"; // loads the WebAssembly (the G-code check runs only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { lintGcode, type LintKind, type LintOptions } from "../src/gcodeLint.ts";

const file = new URL("./fixtures/gcodelint-cases.json.gz", import.meta.url);
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v));

test("G-code check: pinned result for Rust (gcodelint-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, code: string, o: LintOptions) => cases.push({ name, job: copy({ code, o }), want: copy(lintGcode(code, o)) });
  const kinds: LintKind[] = ["mill", "laser", "plasma", "lathe"];

  // the programs of the existing G-code check test, each with every machine kind
  const src = readFileSync(new URL("./gcodeLint.test.ts", import.meta.url), "utf8");
  const progs = new Set<string>();
  for (const m of src.matchAll(/"((?:G|M|\$|\(|;|%|X|g)[^"\n]*)"/g)) if (m[1].includes("\\n")) progs.add(JSON.parse(`"${m[1]}"`));
  [...progs].forEach((p, i) => kinds.forEach(k => add(`lint test program ${i + 1}, ${k}`, p, { kind: k })));

  // real programs from the G-code simulation test
  const sim = JSON.parse(readFileSync(new URL("./fixtures/gcodesim-cases.json", import.meta.url), "utf8")) as { name: string; lines: string[] }[];
  for (const c of sim) if (Array.isArray(c.lines)) for (const k of kinds) add(`sim program ${c.name}, ${k}`, c.lines.join("\n"), { kind: k, bedW: 300, bedH: 200 });

  // by hand: every rule and the odd corners of reading a line
  const hand: [string, string, Partial<LintOptions>?][] = [
    ["inch program", "G20\nG90\nM3 S1000\nG0 X1 Y1\nG1 Z-0.1 F10\nG1 X12 F20\nG0 Z0.2\nM5\nM30", { bedW: 300, bedH: 200 }],
    ["inch then mm", "G20\nG0 X1\nG21\nG0 X1\nM3\nG1 Z-1 F100\nM5\nM2"],
    ["relative moves", "G21\nG91\nG1 X5 F100\nG90\nM30"],
    ["move without mode", "G21\nX10 Y5\nM30"],
    ["machine coordinates", "G21\nG53 G0 Z-5\nG28\nG30 X0\nG92 X0\nG10 L20 P1 X0\nM30"],
    ["several G on a line", "G21 G90 G0 G1 X5 F100\nM3\nG2 G1 X10 Y5 I5 J0\nM5\nM30"],
    ["first value counts", "G21\nM3\nG1 X1 X2 F100 F0 S5 S9000\nM5\nM30", { kind: "laser" as LintKind, sMax: 1000 }],
    ["exponents and odd numbers", "G21\nM3 S1E3\nG1 X1.5e1 Y-.5 Z+0. F1.E2\nG1 X.25e+1\nM5\nM30"],
    ["lower case and spaces", "g21\nm3 s100\ng1 x 10 y 5 f 300\ng0 z5\nm5\nm30"],
    ["comments everywhere", "(start)\nG21 (mm) ;comment\n;only comment\n( nested ( bad ) )\n(open\nclosed)\nG1 X5 F100 (a)(b)\nM30"],
    ["semicolon then return", "G21\nG1 X5 F100 ;a\rb\nM30"],
    ["percent lines", "%\nG21\n%\nM30\n%"],
    ["broken values", "G1 X undefined\nG1 Xnan\n(Infinity in a comment)\n(NaN)\nG0 X[object Object]\nG1 Xnull\n;null\nM30"],
    ["not ascii", "G21\n(Größe – 3 mm)\nG1 X5 F100 ß\n G0 X1\nM30"],
    ["long lines", "G21\n" + "G1 X1.000 Y2.000 Z3.000 F1000 ".repeat(4) + "\n" + "(" + "x".repeat(200) + ")\nM30", { maxLine: 80 }],
    ["short line limit", "G21\nG1 X10 Y10 F100\nM30", { maxLine: 10 }],
    ["after the end", "G21\nM30\nG0 X5\n\nM5"],
    ["no end, tool on", "G21\nM3 S100\nG1 X5 F100"],
    ["tool never on, mill cut", "G21\nG1 X5 Y5 F100\nM30"],
    ["off the bed", "G21\nM3\nG0 X-5 Y10\nG0 X310 Y-0.02\nG0 X100 Y200.02\nM5\nM30", { bedW: 300, bedH: 200 }],
    ["bed of zero", "G21\nG0 X-5 Y-5\nM30", { bedW: 0, bedH: 0 }],
    ["drill in steps", "G21\nM3\nG0 X5 Y5\nG1 Z-2 F100\nG0 Z1\nG0 Z-1.5\nG1 Z-3 F100\nG0 Z5\nG0 Z-3.000001\nG0 Z-3.1\nM5\nM30"],
    ["rapid down at another spot", "G21\nM3\nG0 X5 Y5\nG1 Z-2 F100\nG0 Z1\nG0 X5.004 Y5\nG0 Z-1\nG0 X5.006\nG0 Z-1\nM5\nM30"],
    ["lathe spindle", "G21\nM3 S500\nG1 X10 Z-5 F0.1\nM5\nG1 Z-10\nM30", { kind: "lathe" as LintKind }],
    ["laser raster with S0 overscan", "G21\nM4 S0\nG0 X0 Y0\nG1 X2 S0 F3000\nG1 X10 S500\nG1 X12 S0\nG1 X14 S0\nG0 X0 Y0.1\nG1 X2 S0\nG1 X10 S600\nG1 X12 S0\nM5\nM30", { kind: "laser" as LintKind }],
    ["laser contour with S0 piece", "G21\nM4 S0\nG0 X0 Y0\nG1 X10 S500 F1000\nG1 Y10 S0\nG1 X0 S500\nM5\nM30", { kind: "laser" as LintKind }],
    ["laser line back and forth", "G21\nM4\nG0 X0 Y0\nG1 X10 S500 F1000\nG1 X5 S0\nM5\nM30", { kind: "laser" as LintKind }],
    ["laser arc and Z with S0", "G21\nM4 S0\nG0 X0 Y0\nG2 X10 Y0 I5 J0 F1000\nG1 X20 Z1\nM5\nM30", { kind: "laser" as LintKind }],
    ["laser S over max", "G21\nM4 S1200\nG1 X5 F100\nM5\nM30", { kind: "laser" as LintKind, sMax: 1000 }],
    ["negative S, bad feed", "G21\nM3 S-1\nG1 X5 F0\nG1 X6 F-3\nM5\nM30"],
    ["plasma rapid with torch", "G21\nG0 X1\nM3\nG1 X2 F100\nG0 X50\nG0 X50\nM5\nM30", { kind: "plasma" as LintKind }],
    ["windows line ends", "G21\r\nM3\r\nG1 Z-1 F100\r\nM5\r\nM30\r\n"],
    ["empty", ""],
    // limit cases (found with a fault check on gcodelint.rs)
    ["line exactly at the limit", "G21\nG1 X12 F10\nM30", { maxLine: 10 }],
    ["line of 85 characters, default limit", "G21\nG1 X1.0000000 Y2.0000000 Z3.0000000 F1000.0000 S1000.0000000 A0 B0 C0 I0 J0 K0 R0 P0 Q0\nM30"],
    ["second X ignored", "G21\nG0 X50 X500\nM30", { bedW: 100 }],
    ["G28 with coordinates", "G21\nG0 X1 Y1\nG28 X10 Y10\nM30", { bedW: 5, bedH: 5 }],
    ["laser Z step inside a straight line", "G21\nM4\nG0 X0 Y0\nG1 X10 S500 F1000\nG1 X20 Z1 S0\nG1 X30 S500\nM5\nM30", { kind: "laser" as LintKind }],
    ["laser line with a point 0.05 off", "G21\nM4\nG0 X0 Y0\nG1 X5 S500 F1000\nG1 X6 Y0.05 S0\nG1 X10 Y0 S500\nM5\nM30", { kind: "laser" as LintKind }],
    ["rapid sideways a hair below the surface", "G21\nM3\nG0 X0 Y0\nG1 Z-0.0005 F100\nG0 X10\nM5\nM30", { kind: "mill" as LintKind }],
    ["rapid down a hair deeper than cut", "G21\nM3\nG0 X5 Y5\nG1 Z-2 F100\nG0 Z1\nG0 Z-2.0005\nM5\nM30", { kind: "mill" as LintKind }],
    ["just off the bed edge", "G21\nG0 X-0.05 Y-0.005\nG0 X100.02 Y50.005\nM30", { bedW: 100, bedH: 50 }],
    ["shallow pass after a deep one", "G21\nM3\nG0 X5 Y5\nG1 Z-3 F100\nG1 Z-1\nG0 Z1\nG0 Z-2.5\nM5\nM30", { kind: "mill" as LintKind }],
    ["late laser reports sorted by line", "G21\nM4\nG0 X0 Y0\nG1 X5 S0 F1000\nG1 X5 Y5 S500\nG1 X0 Y5 S600 F0\nM5\nM30", { kind: "laser" as LintKind }],
    ["byte order mark and odd spaces", "G21\n\uFEFF%\nG1 X5 F100\nM30\n\u0085\n\u00a0\u2003"],
    ["long s and sharp s", "G21\nM4 S100\nG1 X5 F100 \u017f2000\n(\u00df)\nG1 X1 \u00df\u00df\u00df\u00df\u00df\u00df\u00df\u00df\nM5\nM30", { kind: "laser" as LintKind, sMax: 1000, maxLine: 20 }],
    ["exponent without digits", "G21\nG0 X5E Y1e+\nG0 X.5E-1\nM30", { bedW: 3, bedH: 3 }],
  ];
  for (const [name, code, more] of hand) for (const k of more?.kind ? [more.kind] : kinds) add(`by hand: ${name}, ${k}`, code, { kind: k, ...(more || {}), ...(more?.kind ? {} : { kind: k }) });
  {
    // more than 200 issues: the list stops there
    let code = "G21\n";
    for (let i = 0; i < 260; i++) code += `G1 X${i} NaN\n`;
    add("over 200 issues, mill", code, { kind: "mill" });
  }

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
