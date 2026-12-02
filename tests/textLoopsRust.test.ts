// Text tool: outlines from the rendered letters (grey image → loops in mm, holes, turning direction, moved to 0/0).
// The answers of the former window code (traceUtil.ts + loopsFromPixels in editor/textTool.ts) are pinned in
// tests/fixtures/textloops-cases.json.gz; `cargo test same_text_loops` and this test ask Rust (imagetrace.rs text_loops).
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/textLoopsRust.test.ts
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { rustNowRaw } from "../src/wasm/rustNow.ts";
import { pathArea, pointInPath } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/textloops-cases.json.gz", import.meta.url);
function rnd(seed: number) { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; }

/** grey images (255 = letter) */
function images(): { w: number; h: number; mm: number; v: number[] }[] {
  const r = rnd(9), out: { w: number; h: number; mm: number; v: number[] }[] = [];
  for (let k = 0; k < 24; k++) {
    const w = 20 + Math.floor(r() * 90), h = 20 + Math.floor(r() * 60), v = new Array(w * h).fill(0);
    const shapes = 1 + Math.floor(r() * 4);
    for (let s = 0; s < shapes; s++) {
      const kind = r(), cx = r() * w, cy = r() * h, R = 3 + r() * Math.min(w, h) / 3, ri = R * (0.3 + r() * 0.5);
      const x0 = Math.floor(r() * w), y0 = Math.floor(r() * h), x1 = x0 + 2 + Math.floor(r() * w / 2), y1 = y0 + 2 + Math.floor(r() * h / 2);
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
        const d = Math.hypot(x - cx, y - cy);
        // soft edges like anti-aliased text: values between 0 and 255
        const disk = Math.max(0, Math.min(1, R - d + 0.5)), hole = Math.max(0, Math.min(1, ri - d + 0.5));
        let val = 0;
        if (kind < 0.35) val = disk;                        // dot
        else if (kind < 0.7) val = Math.max(0, disk - hole); // ring (letter O)
        else val = x >= x0 && x <= x1 && y >= y0 && y <= y1 ? 1 : 0;  // bar
        v[y * w + x] = Math.min(255, v[y * w + x] + Math.round(val * 255));
      }
    }
    if (r() < 0.3) for (let i = 0; i < w * h; i++) if (r() < 0.02) v[i] = 255 - v[i];  // speckles
    out.push({ w, h, mm: 0.05 + r() * 0.3, v });
  }
  out.push({ w: 2, h: 2, mm: 0.1, v: [0, 0, 0, 0] }, { w: 10, h: 10, mm: 0.1, v: new Array(100).fill(255) });
  return out;
}

/** the window's former pipeline, unchanged (only while traceUtil.ts still exists) */
async function windowLoops(val: Float32Array, W: number, H: number, mmPerPx: number) {
  const { marchingSquares, simplifyClosed } = await import("../src/traceUtil.ts" as string);
  let loops: { x: number; y: number }[][] = marchingSquares(val, W, H, 127.5)
    .map((l: any) => simplifyClosed(l, 0.25))
    .filter((l: any) => l.length >= 3 && Math.abs(pathArea(l)) > 2)
    .map((l: any) => l.map((q: any) => ({ x: q.x * mmPerPx, y: (H - q.y) * mmPerPx })));
  const areas = loops.map(l => pathArea(l));
  const holes = loops.map((l, i) => {
    let depth = 0;
    for (let j = 0; j < loops.length; j++) {
      if (j === i || Math.abs(areas[j]) <= Math.abs(areas[i])) continue;
      if (pointInPath(l[0].x, l[0].y, loops[j])) depth++;
    }
    return depth % 2 === 1;
  });
  loops = loops.map((l, i) => ((areas[i] > 0) === !holes[i] ? l : l.slice().reverse()));
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  for (const l of loops) for (const q of l) { if (q.x < minX) minX = q.x; if (q.x > maxX) maxX = q.x; if (q.y < minY) minY = q.y; if (q.y > maxY) maxY = q.y; }
  if (!loops.length) return { loops: [], holes: [], width: 0, height: 0 };
  return { loops: loops.map(l => l.map(q => ({ x: q.x - minX, y: q.y - minY }))), holes, width: maxX - minX, height: maxY - minY };
}

export function textLoopsBody(val: Float32Array, w: number, h: number, mmPerPx: number): Uint8Array {
  const head = new TextEncoder().encode(JSON.stringify({ w, h, mmPerPx }));
  const out = new Uint8Array(4 + head.length + val.length * 4);
  new DataView(out.buffer).setUint32(0, head.length, true);
  out.set(head, 4);
  out.set(new Uint8Array(val.buffer, val.byteOffset, val.length * 4), 4 + head.length);
  return out;
}

test("text tool outlines: pinned answers, and Rust gives the same", async () => {
  const live = existsSync(new URL("../src/traceUtil.ts", import.meta.url));
  if (live) {
    const cases = [];
    for (const im of images()) cases.push({ ...im, want: JSON.parse(JSON.stringify(await windowLoops(new Float32Array(im.v), im.w, im.h, im.mm))) });
    const text = JSON.stringify(cases) + "\n";
    if (process.env.UPDATE_FIXTURES || !existsSync(file)) writeFileSync(file, gzipSync(text, { level: 9 }));
    assert.equal(gunzipSync(readFileSync(file)).toString(), text, "fixture differs – UPDATE_FIXTURES=1 after a wanted change");
  }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as { w: number; h: number; mm: number; v: number[]; want: unknown }[];
  assert.ok(pinned.length > 20 && pinned.filter(c => (c.want as any).loops.length).length > 15, "cases");
  const bad: string[] = [];
  let rustThere = false;
  for (const c of pinned) {
    const r = rustNowRaw<unknown>("text_loops_now", textLoopsBody(new Float32Array(c.v), c.w, c.h, c.mm));
    if (r === null) continue;
    rustThere = true;
    if (JSON.stringify(r) !== JSON.stringify(c.want)) bad.push(`${c.w}×${c.h}: ${JSON.stringify(r).slice(0, 120)} want ${JSON.stringify(c.want).slice(0, 120)}`);
  }
  if (!rustThere && live) return; // Rust's entry not built yet
  assert.ok(rustThere, "no answer from Rust");
  assert.deepEqual(bad.slice(0, 5), [], `${bad.length} differ`);
});
