// Setup sheet: summarizeJob and zeroPosition (src/setupSheet.ts) ask only Rust now (src-tauri/src/setupsheet.rs); pinned
// while TypeScript did it too. Rust must
// read the same operations and tool changes from the G-code and place the zero the same way. Pinned in
// tests/fixtures/setupsheet-cases.json.gz; `cargo test same_setup_sheet` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/setupSheetRust.test.ts
import { near } from "./rustGen.ts"; // loads the WebAssembly (the G-code summary is read only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { summarizeJob, zeroPosition } from "../src/setupSheet.ts";

const file = new URL("./fixtures/setupsheet-cases.json.gz", import.meta.url);

test("setup sheet: pinned result for Rust (setupsheet-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const sum = (name: string, text: string) => {
    const lines = text.split(/\r?\n/);
    cases.push({ name: "summarize: " + name, job: { op: "summarize", lines }, want: JSON.parse(JSON.stringify(summarizeJob(lines))) });
  };
  sum("two operations", "G21 G90\n(--- Pocket A ---)\nG0 Z5\nG0 X10 Y10\nG1 Z-1.5 F300\nG1 X20 Y10 F800\nG1 Z-3\nG1 X10\n(--- Outline ---)\nG1 Z-6 F200\nG1 X0 Y0 F1200\nM5\nM30");
  sum("tool changes with notes", "T1 M6 (Schaftfräser 3 mm)\nG0 X0 Y0\nG1 Z-2 F100\nG1 X5 F500\nM0 (Werkzeug prüfen)\nM01\nT2 M06 (V-Stichel)\nG1 X1 Z-0.5\nM1");
  sum("inch program", "G20\n(-- Inch part --)\nG1 Z-0.1 F20\nG1 X1 Y1 F40\nG21\nG1 Z-1 F100\nG1 X2 F600");
  sum("no marks", "G0 X0 Y0 Z5\nG1 Z-1 F100\nG1 X10 F500\nG2 X20 Y0 I5 J0\nG3 X10 Y0 I-5 J0 F700");
  sum("comments and semicolons", "( header )\n; full comment\nG1 X5 ; trailing Z-99\nG1 Z-2 (Z-50 in a comment) F250\n$H\n$J=G91 X10 F1000\n(---)\n(----  spaced label   ---- )\n(-- a -- b --)\n(- one dash -)\nG1 Z-4");
  sum("odd words", "g1 x1 z-.5 f.5\nG1X2Z-1.F100\nG01 Z - 2 F 300\nG1 Z+1 X-.25\nG1 X Y Z F\nG1 Z1.2.3\nM6\nM2\nM100\nG17 G40 G49");
  sum("rapids only", "G0 X0 Y0\nG0 Z5\nG0 X10 Y10");
  sum("unclosed comment", "G1 Z-1 (not closed F9999\nG1 X5 F100 ((nested) Z-7)\nG1 Z-2");
  sum("feed before motion", "F500\nG1 X1\nG1 Z-1\nG0 X5\nG1 X6 Y6");
  sum("empty", "");
  sum("ß and umlauts in labels", "(--- Fräsen Größe ---)\nG1 Z-1 F100 (Schärfe)\nG1 X1");
  const zero = (name: string, b: { minX: number; minY: number; maxX: number; maxY: number }) =>
    cases.push({ name: "zero: " + name, job: { op: "zero", ...b }, want: zeroPosition(b) });
  zero("bottom left", { minX: 0, minY: 0, maxX: 100, maxY: 50 });
  zero("bottom right", { minX: -100, minY: 1.5, maxX: 2, maxY: 50 });
  zero("top left", { minX: 0, minY: -50, maxX: 100, maxY: -1.9 });
  zero("top right", { minX: -100, minY: -50, maxX: 0, maxY: 0 });
  zero("centre", { minX: -50, minY: -25, maxX: 50, maxY: 25 });
  zero("other", { minX: 10, minY: 10, maxX: 100, maxY: 50 });
  zero("just outside", { minX: 2.0001, minY: 0, maxX: 100, maxY: 50 });
  zero("tiny part at zero", { minX: -1, minY: -1, maxX: 1, maxY: 1 });
  assert.ok(cases.length >= 15, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
