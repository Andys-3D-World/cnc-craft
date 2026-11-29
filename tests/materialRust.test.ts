// Material detection: TypeScript (src/camera/materialDetect.ts) and Rust (src-tauri/src/materialdetect.rs) must find the
// same plate, holes and corners. This test pins the TypeScript answers in tests/fixtures/materialdetect-cases.json.gz
// (images as run lengths of their bytes); `cargo test same_material_detection` runs the same images in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/materialRust.test.ts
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

  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
