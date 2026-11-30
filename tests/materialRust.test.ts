// Material detection is done only in Rust now (src-tauri/src/materialdetect.rs; src/camera/materialDetect.ts asks the
// WebAssembly). Pinned while TypeScript detected too: the same plate, holes and corners. This test pins the TypeScript answers in tests/fixtures/materialdetect-cases.json.gz
// (images as run lengths of their bytes); `cargo test same_material_detection` runs the same images in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/materialRust.test.ts
import "./rustGen.ts"; // loads the WebAssembly (material detection is only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { detectMaterial, type Img } from "../src/camera/materialDetect.ts";
import { detectJob, detectSummary } from "../src/camera/materialRust.ts";

const file = new URL("./fixtures/materialdetect-cases.json.gz", import.meta.url);

/** Bild malen: Bett grau mit leichtem Muster, Platte (gedrehtes Rechteck) in eigener Farbe, Löcher, durchsichtiger Rand */
function paint(w: number, h: number, o: { plate?: { cx: number; cy: number; a: number; b: number; rot: number; rgb: [number, number, number] }; holes?: [number, number, number][]; clear?: number; light?: number }): Img {
  const data = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = (y * w + x) * 4, noise = ((x * 7 + y * 13) % 5) - 2, light = o.light ?? 1;
    let rgb: [number, number, number] = [110 + noise, 112 + noise, 108 + noise];
    if (o.plate) {
      const p = o.plate, dx = x - p.cx, dy = y - p.cy, c = Math.cos(p.rot), s = Math.sin(p.rot);
      const u = dx * c + dy * s, v = -dx * s + dy * c;
      const inHole = (o.holes || []).some(([hx, hy, r]) => Math.hypot(x - hx, y - hy) < r);
      if (Math.abs(u) < p.a && Math.abs(v) < p.b && !inHole) rgb = [p.rgb[0] + noise, p.rgb[1] + noise, p.rgb[2] + noise];
    }
    data[i] = Math.min(255, Math.round(rgb[0] * light)); data[i + 1] = Math.min(255, Math.round(rgb[1] * light)); data[i + 2] = Math.min(255, Math.round(rgb[2] * light));
    data[i + 3] = o.clear && (x < o.clear || y < o.clear) ? 0 : 255;
  }
  return { w, h, data };
}
/** Bytes als Lauflängen [Wert, Anzahl] */
function byteRuns(...parts: Uint8Array[]): [number, number][] {
  const out: [number, number][] = [];
  for (const p of parts) for (const v of p) { const l = out[out.length - 1]; if (l && l[0] === v) l[1]++; else out.push([v, 1]); }
  return out;
}

test("material detection: pinned result for Rust (materialdetect-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; bytes: [number, number][]; want: unknown }[] = [];
  const add = (name: string, cur: Img, ref: Img | null, mmPerPx: number, sens = 0, minHole = 30) => {
    const res = detectMaterial(cur, ref, mmPerPx, sens, minHole);
    cases.push({ name, job: detectJob(cur, ref, mmPerPx, sens, minHole), bytes: byteRuns(cur.data, ...(ref ? [ref.data] : [])), want: JSON.parse(JSON.stringify(detectSummary(res))) });
  };
  const W = 90, H = 64, bed = paint(W, H, {});
  const plywood = { cx: 45, cy: 32, a: 28, b: 18, rot: 0, rgb: [200, 170, 120] as [number, number, number] };
  add("plate with the empty bed", paint(W, H, { plate: plywood }), bed, 2);
  add("turned plate with holes", paint(W, H, { plate: { ...plywood, rot: 0.3 }, holes: [[40, 30, 6], [58, 36, 3]] }), bed, 2, 0, 20);
  add("small holes ignored", paint(W, H, { plate: plywood, holes: [[45, 32, 2]] }), bed, 2, 0, 200);
  add("brighter light on the plate photo", paint(W, H, { plate: plywood, light: 1.15 }), bed, 2);
  add("fine scale (more blur)", paint(W, H, { plate: { ...plywood, rot: -0.2 }, holes: [[45, 32, 5]] }), bed, 0.5, 10, 5);
  add("sensitivity low and high", paint(W, H, { plate: { ...plywood, rgb: [125, 126, 118] } }), bed, 2, -50);
  add("sensitivity high", paint(W, H, { plate: { ...plywood, rgb: [125, 126, 118] } }), bed, 2, 50);
  add("no reference, bright plate", paint(W, H, { plate: plywood }), null, 2);
  add("no reference, dark plate", paint(W, H, { plate: { ...plywood, rgb: [30, 30, 35] } }), null, 2);
  add("transparent border", paint(W, H, { plate: plywood, clear: 6 }), paint(W, H, { clear: 6 }), 2);
  add("nothing on the bed", bed, bed, 2);
  add("plate reaching the edge", paint(W, H, { plate: { ...plywood, a: 60, b: 40 } }), bed, 2);
  add("reference of another size", paint(W, H, { plate: plywood }), paint(W - 1, H, {}), 2);
  // limit cases (found with a fault check on materialdetect.rs)
  const rnd = (seed: number) => () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
  const noisy = (img: Img, amount: number, seed: number) => { const r = rnd(seed), d = img.data.slice(); for (let i = 0; i < d.length; i++) if (i % 4 !== 3) d[i] = Math.max(0, Math.min(255, d[i] + Math.round((r() - 0.5) * amount))); return { ...img, data: d }; };
  add("noisy plate, no reference", noisy(paint(W, H, { plate: plywood }), 120, 1), null, 2);
  add("noisy plate and noisy reference", noisy(paint(W, H, { plate: { ...plywood, rgb: [150, 140, 120] } }), 90, 2), noisy(bed, 90, 3), 2);
  add("plate at the right edge", noisy(paint(W, H, { plate: { ...plywood, cx: 75 } }), 40, 4), bed, 2);
  add("reference with a transparent border", paint(W, H, { plate: plywood }), paint(W, H, { clear: 8 }), 2);
  add("sensitivity over the limit", paint(W, H, { plate: { ...plywood, rgb: [125, 126, 118] } }), bed, 2, 80);
  add("sensitivity under the limit", paint(W, H, { plate: { ...plywood, rgb: [125, 126, 118] } }), bed, 2, -80);
  {
    // left half bright, right half dark: exactly half of the edge is bright
    const d = new Uint8Array(W * H * 4);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) { const i = (y * W + x) * 4, v = x < W / 2 ? 220 : 40; d[i] = d[i + 1] = d[i + 2] = v; d[i + 3] = 255; }
    add("half bright, half dark, no reference", { w: W, h: H, data: d }, null, 2);
  }
  add("two plates of the same size", paint(W, H, { plate: { ...plywood, cx: 22, a: 14, b: 12 } }).data.map((v, i) => {
    const two = paint(W, H, { plate: { ...plywood, cx: 66, a: 14, b: 12 } }).data[i];
    return i % 4 === 3 ? v : Math.max(v, two);
  }).reduce((img, _v, _i, arr) => img ?? { w: W, h: H, data: Uint8Array.from(arr) }, null as Img | null)!, bed, 2);
  add("big hole below the minimum: becomes plate", paint(W, H, { plate: plywood, holes: [[45, 32, 5]] }), bed, 2, 0, 1000);

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});

// In the app Rust's answer (the summary with masks as runs) becomes the result again: from the window's summary it must give
// back the window's result exactly; runs that do not fit the size are refused.
test("material detection: the answer is read back to the same result", async () => {
  const { detectSummary, detectFromSummary, runsToMask } = await import("../src/camera/materialRust.ts");
  const { detectMaterial } = await import("../src/camera/materialDetect.ts");
  const w = 40, h = 30, data = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = (y * w + x) * 4, on = x > 6 && x < 34 && y > 5 && y < 25 && !(x > 15 && x < 20 && y > 12 && y < 17);
    data[i] = data[i + 1] = data[i + 2] = on ? 220 : 30; data[i + 3] = 255;
  }
  const res = detectMaterial({ w, h, data } as any, null, 2, 50, 0)!;
  const back = detectFromSummary(JSON.parse(JSON.stringify(detectSummary(res))))!;
  assert.deepEqual({ ...back, plate: [...back.plate], holes: [...back.holes] }, { ...res, plate: [...res.plate], holes: [...res.holes] });
  assert.equal(runsToMask([2, 3], 6), null);
  assert.deepEqual([...runsToMask([2, 3, 1], 6)!], [0, 0, 1, 1, 1, 0]);
});
