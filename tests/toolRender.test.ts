// Photo-like tool picture for the tool library: true to scale, and without a screen it falls back to the line drawing
import "./rustGen.ts"; // loads the WebAssembly (tool outline comes from Rust)
import test from "node:test";
import assert from "node:assert/strict";
import { toolImageTag } from "../src/toolRender.ts";
import { toolSideSvg, toolEndSvg, type ToolGeom } from "../src/toolGraphics.ts";

const g: ToolGeom = { type: "endmill", diameter: 6, shankDia: 6, fluteLen: 20, length: 50, flutes: 2, helix: "up", angle: 90, tipDia: 0, cornerR: 0 };
test("without a screen: no picture, the drawing falls back to lines", () => {
  assert.equal(toolImageTag({ g, cut: [[0, 0], [3, 0], [3, 20]], rest: [[3, 20], [3, 50]] }, "side", { x0: -3, x1: 3, y0: 0, y1: 50 }, 30, 250, ""), null);
  const svg = toolSideSvg(g, { w: 120, h: 300, dims: true });
  assert.ok(svg.includes("<path") && !svg.includes("<image"));
  assert.ok(svg.includes("Ø 6"));
  assert.ok(toolEndSvg(g, 80).includes("<circle"));
});

// Without the Rust UI (as here) the picture, the mill mesh and the drill come from the Rust core (src-wasm, toolmesh.rs)
test("Rust core: side picture true to scale with the colour ring, end picture round", async () => {
  const { rustPictureNow, rustMillMesh, rustCutter, toolJob } = await import("../src/toolRust.ts");
  const job = (view: "side" | "end", frame: [number, number, number, number], w: number, h: number) =>
    ({ tool: toolJob(g), cut: [[0, 0], [3, 0], [3, 20]] as [number, number][], rest: [[3, 20], [3, 50]] as [number, number][], ring: [1, 0, 0] as [number, number, number], view, frame, w, h });
  const W = 60, H = 500, px = rustPictureNow(job("side", [-3, 3, 0, 50], W, H))!;
  assert.ok(px && px.length === W * H * 4);
  const row = (y: number) => { let n = 0; for (let x = 0; x < W; x++) if (px[(y * W + x) * 4 + 3]) n++; return n; };
  assert.equal(row(100), W, "shank: 6 mm = whole width");
  assert.ok(row(2) >= W - 1 && row(H - 3) > 0, "top and tip are inside the picture");
  assert.ok(row(400) < W, "flutes: narrower than the full diameter somewhere");
  let red = 0;
  for (let i = 0; i < px.length; i += 4) if (px[i] > 120 && px[i + 1] < 60 && px[i + 2] < 60) red++;
  assert.ok(red > 200, `${red} red pixels`);
  const S = 80, end = rustPictureNow(job("end", [-3, 3, -3, 3], S, S))!;
  assert.equal(end[3], 0, "corner stays empty");
  assert.equal(end[((S / 2) * S + S / 2) * 4 + 3], 255, "centre is filled");
  const m = rustMillMesh(g, { R: 3, shankR: 3, fluteLen: 20, stickout: 30, holderR: 9.5, holderH: 18, spindleR: 26, spindleH: 70 }, [[0, 0], [3, 0], [3, 20]])!;
  assert.ok(m.solid.length > 0 && m.solid.length % 30 === 0 && m.ghost.length % 30 === 0);
  const c = rustCutter([[0, 0], [3, 2], [3, 30]], { flutes: 2, core: 0.34, rate: 0.2, split: Infinity })!;
  assert.ok(c.length > 0 && c.length % 30 === 0 && c.every(Number.isFinite));
});
