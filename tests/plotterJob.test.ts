// Plotter job from the window (src/plotterJob.ts) → Rust (src-tauri/src/plotter.rs).
// This test pins the job the window builds for a few shapes in tests/fixtures/plotter-job.json; `cargo test plotter`
// (window_job_fixture_gives_hpgl) reads the same file and checks the HPGL Rust makes from it. So the field names of
// the job are tested on both sides without the app. After a wanted change: UPDATE_FIXTURES=1 node --test tests/plotterJob.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { MM_TO_PIXEL as K } from "../src/shapeTransform.ts";
import { buildPlotterJob, cleanPlotter, PLOTTER_DEFAULTS, penOf, type PlotterSettings } from "../src/plotterCore.ts";

const TX = { header: "H", pen: "P {n}", end: "E" };
const plotterJob = (all: any[], bed: { w: number; h: number }, s: PlotterSettings) => buildPlotterJob(all, bed, s, TX);

const shapes = [
  { id: "a", type: "rect", x: 10 * K, y: 10 * K, w: 40 * K, h: 30 * K },
  { id: "b", type: "rect", x: 20 * K, y: 20 * K, w: 10 * K, h: 10 * K, plotPen: 2 },
  { id: "c", type: "line", x: 60 * K, y: 10 * K, w: 20 * K, h: 0 },
  { id: "d", type: "rect", x: 0, y: 0, w: 5 * K, h: 5 * K, keepOut: true },
  { id: "e", type: "image", x: 0, y: 0, w: 5 * K, h: 5 * K },
  { id: "f", type: "line", x: 0, y: 0, w: 5 * K, h: 0, foldLine: true }
];

test("plotter job: paths in mm, keep-out/picture/fold line left out, fixed field names", () => {
  const settings = cleanPlotter({ ...PLOTTER_DEFAULTS, knifeOffset: 0, overcut: 0, toOrigin: false, turn: false });
  const { job, images } = plotterJob(shapes, { w: 600, h: 1000 }, settings);
  assert.equal(images, 1);
  assert.equal(job.paths.length, 3);
  assert.deepEqual(job.paths[2], { pts: [[60, 10], [80, 10]], closed: false, pen: 1 });
  assert.equal(job.paths[1].pen, 2);
  // the texts depend on the language – the fixture keeps them fixed
  const out = JSON.stringify(job, null, 1) + "\n";
  const file = new URL("./fixtures/plotter-job.json", import.meta.url);
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, out);
  assert.equal(readFileSync(file, "utf8"), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/plotterJob.test.ts after a wanted change");
});

test("plotter job: a pen plotter keeps fold lines", () => {
  const { job } = plotterJob(shapes, { w: 600, h: 1000 }, cleanPlotter({ kind: "pen" }));
  assert.equal(job.paths.length, 4);
});

test("plotter settings are cleaned", () => {
  const s = cleanPlotter({ kind: "laser", format: "x", speed: -5, knifeOffset: "0.3", overcut: 99, penMode: "?", upCmd: 7, mirror: "yes" });
  assert.equal(s.kind, "cut");
  assert.equal(s.format, "hpgl");
  assert.equal(s.speed, 0);
  assert.equal(s.knifeOffset, 0.3);
  assert.equal(s.overcut, 20);
  assert.equal(s.penMode, "z");
  assert.equal(s.upCmd, "");
  assert.equal(s.mirror, false);
  assert.deepEqual(cleanPlotter(null), PLOTTER_DEFAULTS);
  assert.equal(penOf({ plotPen: 3 }), 3);
  assert.equal(penOf({ plotPen: 99 }), 1);
  assert.equal(penOf({}), 1);
});

test("plotter sending: settings cleaned, button only when it may send", async () => {
  const { cleanSend, sendBlock } = await import("../src/plotterCore.ts");
  assert.deepEqual(cleanSend(null), { port: "", baud: 9600, flow: "software" });
  assert.deepEqual(cleanSend({ port: "/dev/cu.usbserial-1", baud: 38400, flow: "hardware" }), { port: "/dev/cu.usbserial-1", baud: 38400, flow: "hardware" });
  assert.deepEqual(cleanSend({ baud: 12345, flow: "x", port: 5 }), { port: "", baud: 9600, flow: "software" });
  const ok = { inApp: true, sending: false, format: "hpgl" as const, port: "/dev/cu.x" };
  assert.equal(sendBlock(ok), null);
  assert.equal(sendBlock({ ...ok, inApp: false }), "plt.onlyApp");
  assert.equal(sendBlock({ ...ok, sending: true }), "plt.send.busy");
  assert.equal(sendBlock({ ...ok, format: "gcode" }), "plt.send.onlyHpgl");
  assert.equal(sendBlock({ ...ok, port: "" }), "plt.send.noPort");
});
