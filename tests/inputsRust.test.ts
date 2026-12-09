// Typed values, command line, small shapes, stock fit, image size and router dial (the dial only in Rust): TypeScript and Rust
// (src-tauri/src/inputs.rs) must read and compute the same. This test pins the TypeScript answers in
// tests/fixtures/inputs-cases.json.gz; `cargo test same_inputs` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/inputsRust.test.ts
import { near } from "./rustGen.ts"; // loads the WebAssembly (typed values and small shapes are read only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { lockPoint } from "../src/editor/typedValues.ts";
import { centerArc, ringInner, slotPoints, starPoints } from "../src/editor/drawShapes.ts";
import { countOutside, deepestZ } from "../src/stockFit.ts";
import { rasterPlan } from "../src/editor/toImage.ts";
import { dialRust } from "./camParts.ts";
import { cmdLineSummary } from "../src/editor/inputsRust.ts";
import { parseCommand } from "../src/editor/cmdParse.ts";

const file = new URL("./fixtures/inputs-cases.json.gz", import.meta.url);
const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v ?? null));

test("command words are only own entries", () => {
  assert.equal(parseCommand("constructor"), null);
  assert.equal(parseCommand("toString"), null);
  assert.equal(parseCommand("_LINE"), "line");
});

test("inputs: pinned result for Rust (inputs-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  const texts = ["", "100", "100/3", "2*(40+5)", "12,5", "10mm", "2cm", "0.5in", "1/2\"", "1 1/2", "-1-3/4 in", "3 1/0", "2x3", "6×7", "8÷2", "9:3",
    "((1+2)*3", "1+", "-(-5)", "+-+3", ".5", "7.", "1e3", "  12  MM  ", "10 INCH", "45°", "30deg", "30 DEG ", "10deg°", "1/0", "5€",
    "L", "_rec", "REC", "c", "constructor", "toString", "__proto__", "tan", "HOR", "İ", "?", "help",
    "100,50", "100;50", "12,5;7,5", "100 50", "@30,0", "@100<45", "100<45", "@", "80", "@ 5", "1,2,3", "a,b", "10mm,2cm", "@-5<-90deg", "1;2;3", "   ",
    // Grenzfälle aus einer Fehler-Probe
    "2X3", "1+".repeat(100) + "1", "1+".repeat(99) + "1", "1e308*10", "1;2;3,4", "1,2,3 4", "1,5 2,5"];
  const last = { x: 10, y: 20 };
  for (const t of texts) {
    add(`cmdLine ${JSON.stringify(t)}`, { op: "cmdLine", text: t, last, mouseDir: 0.7, inch: false }, cmdLineSummary(t, last, 0.7, false));
    add(`cmdLine inch ${JSON.stringify(t)}`, { op: "cmdLine", text: t, last: null, mouseDir: null, inch: true }, cmdLineSummary(t, null, null, true));
  }

  const lk = (name: string, tool: string, from: { x: number; y: number }, mouse: { x: number; y: number }, a?: number, b?: number, fromCenter = false) =>
    add("lock: " + name, { op: "lock", tool, from, mouse, a, b, fromCenter }, lockPoint(tool, from, mouse, { a, b }, fromCenter));
  lk("line length", "line", { x: 0, y: 0 }, { x: 30, y: 40 }, 100);
  lk("line angle only", "line", { x: 5, y: 5 }, { x: 30, y: 40 }, undefined, 30);
  lk("line both", "line", { x: 5, y: 5 }, { x: -3, y: 2 }, 50, -120);
  lk("circle diameter", "circle", { x: 0, y: 0 }, { x: 3, y: 4 }, 20);
  lk("polygon no mouse move", "polygon", { x: 1, y: 1 }, { x: 1, y: 1 }, 10);
  lk("rect width only", "rect", { x: 0, y: 0 }, { x: -30, y: 12 }, 50);
  lk("rect from centre", "rect", { x: 0, y: 0 }, { x: 30, y: -12 }, 50, 20, true);
  lk("nothing typed", "rect", { x: 0, y: 0 }, { x: 3, y: 4 });

  const st = (name: string, cx: number, cy: number, r: number, n: number, inner: number, a: number) => add("star: " + name, { op: "star", cx, cy, r, n, inner, a }, starPoints(cx, cy, r, n, inner, a));
  st("five tips", 10, 20, 30, 5, 0.5, 0);
  st("odd numbers", -3, 7, 12.5, 7.6, 1.2, 1.1);
  st("too few tips, tiny inner", 0, 0, 10, 1, 0.01, -0.3);
  const sl = (name: string, x0: number, y0: number, x1: number, y1: number) => add("slot: " + name, { op: "slot", x0, y0, x1, y1 }, slotPoints(x0, y0, x1, y1));
  sl("wide", 0, 0, 80, 20); sl("tall drawn backwards", 30, 50, 10, -10); sl("square", 0, 0, 20, 20);
  for (const [o, w] of [[20, 5], [20, 20], [20, 0], [5, 4.999999]]) add(`ring ${o}/${w}`, { op: "ring", outer: o, wall: w }, ringInner(o, w));
  const ca = (name: string, c: any, s: any, m: any, ccw: boolean, snap: number) => add("arc: " + name, { op: "centerArc", c, start: s, mouse: m, ccw, snapRad: snap }, centerArc(c, s, m, ccw, snap));
  ca("quarter ccw", { x: 0, y: 0 }, { x: 10, y: 0 }, { x: 0, y: 5 }, true, 0);
  ca("quarter cw", { x: 0, y: 0 }, { x: 10, y: 0 }, { x: 0, y: 5 }, false, 0);
  ca("snapped", { x: 3, y: 4 }, { x: 13, y: 4 }, { x: 5, y: 11 }, true, Math.PI / 12);
  ca("no length", { x: 0, y: 0 }, { x: 10, y: 0 }, { x: 20, y: 0 }, false, 0);
  ca("start on the centre", { x: 0, y: 0 }, { x: 0, y: 0 }, { x: 20, y: 0 }, true, 0);

  const gc = "G21\nG90\nG0 Z5\nG1 Z-1.5 F100 (Z-9 in a comment)\nG1 Z-2.25 ;Z-8\nG38.2 Z-20 F50\nG53 G0 Z-30\nG91\nG1 Z-40\nG90\nG1 Z.5\nG1 Z -3.\nG10 L20 Z-50\nG901 Z-60\nG1 Z-0.75\r\nX1 Z-\nG100 Z-4";
  const boxes = [{ x0: 0, y0: 0, x1: 50, y1: 30 }, { x0: -0.1, y0: 5, x1: 10, y1: 10 }, { x0: 90, y0: 90, x1: 100.04, y1: 100 }, { x0: 95, y0: 95, x1: 100.06, y1: 99 }];
  add("stock fit", { op: "stockFit", boxes, stock: { x: 0, y: 0, w: 100, h: 100 }, gcode: gc }, { outside: countOutside(boxes, { x: 0, y: 0, w: 100, h: 100 }), deepest: deepestZ(gc) });
  const box2 = [{ x0: -0.03, y0: 1, x1: 5, y1: 5 }, { x0: 1, y0: -0.03, x1: 5, y1: 5 }, { x0: 1, y0: 1, x1: 100.03, y1: 5 }, { x0: 1, y0: 1, x1: 5, y1: 100.03 }];
  for (const [name, g] of [["G91.1 is not relative", "G91.1\nG1 Z-7\n"], ["G10 skipped", "G10 L20 Z-50\nG1 Z-1\n"], ["Z-.5", "G0 Z5\nG1 Z-.5\n"],
    ["comment splits a word", "G0 Z5\nG9(x)1\nG1 Z-6\n"], ["G53 and G28 skipped", "G53 Z-9\nG28 Z-8\nG30 Z-7\nG92 Z-6\nG38.3 Z-5\nG1 Z-2\n"]]) {
    add("stock fit: " + name, { op: "stockFit", boxes: box2, stock: { x: 0, y: 0, w: 100, h: 100 }, gcode: g }, { outside: countOutside(box2, { x: 0, y: 0, w: 100, h: 100 }), deepest: deepestZ(g) });
  }
  add("stock fit, nothing deep", { op: "stockFit", boxes: [], stock: { x: 5, y: 5, w: 10, h: 10 }, gcode: "G0 Z5\nG91\nG1 Z-1\n" }, { outside: 0, deepest: deepestZ("G0 Z5\nG91\nG1 Z-1\n") });

  const rp = (name: string, b: { minX: number; minY: number; maxX: number; maxY: number }, dpi: number, maxPx = 8000) => {
    const p = rasterPlan(b, dpi, maxPx);
    add("rasterPlan: " + name, { op: "rasterPlan", ...b, dpi, maxPx }, { pw: p.pw, ph: p.ph, dpi: p.dpi, intervalMm: p.intervalMm, limited: p.limited,
      corners: [p.toPixel(b.minX, b.minY), p.toPixel(b.maxX, b.maxY), p.toPixel((b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2)] });
  };
  rp("A4 at 254 dpi", { minX: 0, minY: 0, maxX: 420, maxY: 594 }, 254);
  rp("too big", { minX: -100, minY: 20, maxX: 4000, maxY: 300 }, 600);
  rp("exactly at the limit", { minX: 0, minY: 0, maxX: 1600, maxY: 100 }, 254, 800 * (254 / 25.4));
  rp("odd size rounds", { minX: 0, minY: 0, maxX: 20.14, maxY: 10.06 }, 254);
  rp("tiny, low dpi", { minX: 1, minY: 1, maxX: 1.002, maxY: 1.001 }, 0.01, 50);

  for (const [model, own] of [["makita", ""], ["dewalt", ""], ["own", "10000, 15000;20000 25000"], ["own", "9000 8000"], ["own", "100 200"], ["own", "1.5.2 20000"], ["own", "10000 70000"], ["own", "500 60000"], ["own", "10000 10000 20000"], ["none", ""]]) {
    for (const rpm of [8000, 9690, 9800, 10000, 11000, 12000, 14500, 22000, 26999, 30000, 31000, 0, 18200]) {
      // only in Rust now (routerDial.ts lost dialFor/dialTable on 9.12.2026): Rust's answer must match the pinned one
      add(`dial ${model} ${own} ${rpm}`, { op: "dial", model, own, rpm }, dialRust(model, own, rpm));
    }
  }

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
