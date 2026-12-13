// REFERENCE OF THE MACROS for the twin test of the native trial app (native/src/macros.rs): runs the app's own
// src/macros.ts (macroLines, macroProblem, macroBlock, sanitizeMacros, buildMacroFile, parseMacroFile) on fixed cases.
//
//   node native/tests/macro-fixtures.ts
// writes native/tests/fixtures/macro-twins.json; `cd native && cargo test --release macros` compares.
// New ids come from a counter that restarts for every case (the app rolls dice), so the file is the same every run.
import { writeFileSync } from "node:fs";
import { macroLines, macroProblem, macroBlock, sanitizeMacros, buildMacroFile, parseMacroFile } from "../../src/macros.ts";

const counter = () => { let n = 0; return () => "n" + (++n); };

const GCODES = [
  "G0 X10 Y10",
  "  G21 G90   (metric)  \r\nG0 X0 Y0 ; home\n\n\n",
  "(only a comment)\n; and another",
  "$H\n$J=G91 X1 F100 ; keeps the comment",
  "[ESP401]P=53 T=S V=a;b(c)",
  "G0 X1 (open comment\nG0 Y2)",
  "G1 X1 (a) (b) F100",
  "G0\tX1 Y2",
  "M3 S1000\nG4 P2\nM5",
  "G0 X1 ?",
  "G0 X1!",
  "M117 Grüße",
  "G0 X" + "1".repeat(80),
  "G0 X" + "1".repeat(66),
  "G0 X" + "1".repeat(67),
  "x".repeat(4001),
  "",
  "   \n\t\n",
  "%wait\n%x0 = posx\nG0 X[x0 + 10]",
  "G0 X1 ;a\rb",
  "G0 X1; ",
  " G0 X1 ",
  "G0 X1 (x)(y)Y2",
];

const lines = GCODES.map(gcode => ({ gcode, lines: macroLines(gcode), problem: macroProblem(gcode) }));

const STATES = ["", "Idle", "Run", "Alarm", "Hold", "Jog"];
const block: unknown[] = [];
for (const connected of [false, true]) for (const jobActive of [false, true]) for (const busy of [false, true]) for (const state of STATES) {
  const i = { connected, state, jobActive, busy };
  block.push({ in: i, out: macroBlock(i) });
}

const RAWS: unknown[] = [
  [{ id: "a1", name: "Park", gcode: "G0 X0 Y0", confirmed: true }, { id: "a1", name: "Twin id", gcode: "G0 X1" }],
  [{ id: "bad id!", name: "  Spaces  ", gcode: "G0\r\nX1", confirmed: "yes" }],
  [{ name: "", gcode: "G0" }, { name: "x", gcode: "   " }, null, 5, "str", [1, 2], { name: 12, gcode: "M5" }],
  [{ name: "Tab\tand\u0001ctl\u007f", gcode: "M5", id: "x".repeat(41) }],
  [{ name: "L".repeat(60), gcode: "G0 X" + "9".repeat(4100), id: "ok_id-1" }],
  [{ name: true, gcode: "M9", id: "b", confirmed: true }, { name: ["a", "b"], gcode: "M8" }, { name: { x: 1 }, gcode: "M7" }],
  Array.from({ length: 55 }, (_, i) => ({ id: "m" + i, name: "M" + i, gcode: "G0 X" + i })),
  { not: "a list" },
  [{ name: "Ünïcödé 😀", gcode: "G0 X1", id: "u" }],
];
const sanitize: unknown[] = [];
for (const raw of RAWS) for (const fromFile of [false, true]) sanitize.push({ raw, fromFile, out: sanitizeMacros(raw, fromFile, counter()) });

const LISTS: unknown[] = [
  [],
  [{ id: "a", name: "Park", gcode: "G0 X0 Y0\nM5", confirmed: true }, { id: "b", name: "Grüße \"quoted\"", gcode: "$H" }],
];
const files = LISTS.map(list => ({ list, file: buildMacroFile(sanitizeMacros(list, false, counter())) }));

const TEXTS = [
  buildMacroFile(sanitizeMacros(LISTS[1], false, counter())),
  "not json",
  "null",
  JSON.stringify({ format: "other", macros: [] }),
  JSON.stringify({ format: "cnc-craft-macros", macros: {} }),
  JSON.stringify({ format: "cnc-craft-macros", version: 9, macros: [{ id: "keep?", name: "A", gcode: "M5", confirmed: true }, { name: "", gcode: "x" }] }),
];
const parse = TEXTS.map(text => {
  try { return { text, out: parseMacroFile(text, counter()) }; } catch (e) { return { text, out: { error: (e as Error).message } }; }
});

const out = { lines, block, sanitize, files, parse };
writeFileSync(new URL("./fixtures/macro-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
console.log("macro-twins.json:", lines.length, block.length, sanitize.length, files.length, parse.length);
