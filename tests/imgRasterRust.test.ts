// Image engraving (resample, adjust, raster methods) is calculated only in Rust (src-tauri/src/imgraster.rs); the
// functions in src/raster/dither.ts call it as WebAssembly. Both this test and `cargo test` build the same test image and
// read the same cases (fixtures/imgraster-cases.json) and compare with the pinned result (fixtures/imgraster-expected.json,
// checksums of the exact 32-bit numbers – recorded from the former TypeScript, removed on 1.12.2026). Methods that use sin/cos/atan2 per pixel (spiral, waves, crosshatch,
// rotated dot and line screens) may differ in single edge pixels between engines – for those the pixels themselves are
// stored and the differences are counted (at most 1 in 2000).
// After a wanted change:  UPDATE_FIXTURES=1 npm test   then   cd src-tauri && cargo test imgraster
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { resample, applyAdjust, toGray, curveLut, autoAdjust, stats, NO_ADJUST, type Adjust, type RasterSettings } from "../src/raster/dither.ts";
import { decodeBurn, rasterJob } from "../src/raster/rasterRust.ts";
import { rasterize, removeBackground } from "./camParts.ts";

const dir = new URL("./fixtures/", import.meta.url);
const read = (name: string) => readFileSync(new URL(name, dir), "utf8");
interface Job { sw: number; sh: number; gw: number; gh: number; adjust: Adjust; raster: RasterSettings }
interface Case { name: string; seed: number; job: Job }
const cases: Case[] = JSON.parse(read("imgraster-cases.json"));

/** Test image: gradient, rectangles, a disc and noise – only + − × ÷ and whole-number random, the same in Rust */
function testImage(w: number, h: number, seed: number): Float32Array {
  let s = seed >>> 0;
  const rnd = () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
  const g = new Float32Array(w * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const u = x / w, v = y / h;
    let val = 0.15 + 0.7 * u * (1 - 0.5 * v);
    if (u > 0.2 && u < 0.45 && v > 0.3 && v < 0.7) val = 0.05;
    if (u > 0.6 && u < 0.9 && v > 0.1 && v < 0.35) val = 0.95;
    const dx = u - 0.7, dy = v - 0.7;
    if (dx * dx + dy * dy < 0.03) val = 0.5 + 0.4 * (dx + dy) * 4;
    val += (rnd() - 0.5) * 0.08;
    g[y * w + x] = val < 0 ? 0 : val > 1 ? 1 : val;
  }
  return g;
}
/** FNV-1a over the bytes of the 32-bit numbers */
function fnv(v: Float32Array): number {
  const b = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  let h = 0x811c9dc5;
  for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i], 16777619);
  return h >>> 0;
}
const usesAngles = (r: RasterSettings) => ["spiral", "waves", "crosshatch"].includes(r.method) || ((r.method === "halftone" || r.method === "lines") && r.angle !== 0);

function steps(base: Float32Array, j: Job) {
  const small = resample(base, j.sw, j.sh, j.gw, j.gh);
  const g = applyAdjust(small, j.gw, j.gh, j.adjust);
  return { small, g, burn: rasterize(g, j.gw, j.gh, j.raster) };
}
function result(c: Case) {
  const base = testImage(c.job.sw, c.job.sh, c.seed);
  const { small, g, burn } = steps(base, c.job);
  const on = burn.reduce((s, b) => s + (b >= 0.5 ? 1 : 0), 0);
  return {
    burn,
    dump: {
      image: fnv(base), resampled: fnv(small), adjusted: fnv(g), on,
      ...(usesAngles(c.job.raster) ? { bits: Array.from(burn, b => (b >= 0.5 ? "1" : "0")).join("") } : { burn: fnv(burn) })
    }
  };
}

test("image engraving (Rust as WebAssembly) gives the pinned result for every shared case", () => {
  const now: Record<string, ReturnType<typeof result>["dump"]> = {};
  for (const c of cases) now[c.name] = result(c).dump;
  assert.equal(Object.keys(now).length, cases.length, "case names must be unique");
  if (process.env.UPDATE_FIXTURES) writeFileSync(new URL("imgraster-expected.json", dir), JSON.stringify(now).replace(/},"/g, "},\n\"") + "\n");
  const pinned: typeof now = JSON.parse(read("imgraster-expected.json"));
  assert.deepEqual(Object.keys(pinned), cases.map(c => c.name));
  for (const c of cases) {
    const a = now[c.name], b = pinned[c.name];
    if (a.bits === undefined) { assert.deepEqual(a, b, c.name); continue; }
    // sin/cos per pixel: another processor may flip single edge pixels
    assert.deepEqual({ ...a, bits: 0, on: 0, adjusted: 0 }, { ...b, bits: 0, on: 0, adjusted: 0 }, c.name);
    let d = 0;
    for (let i = 0; i < a.bits.length; i++) if (a.bits[i] !== b.bits![i]) d++;
    assert.ok(a.bits.length === b.bits!.length && d * 2000 <= a.bits.length, `${c.name}: ${d} pixels differ`);
  }
});

test("the cases cover every raster method, growing and shrinking, and every adjustment", () => {
  const methods = new Set(cases.map(c => c.job.raster.method));
  for (const m of ["threshold", "floyd", "jarvis", "stucki", "atkinson", "sierra", "bayer", "halftone", "lines", "gray", "stipple", "spiral", "waves", "crosshatch"]) assert.ok(methods.has(m as never), m);
  assert.ok(cases.some(c => c.job.gw > c.job.sw) && cases.some(c => c.job.gw < c.job.sw));
  for (const k of ["gamma", "brightness", "contrast", "sharpen", "denoise", "local"] as const) assert.ok(cases.some(c => (c.job.adjust[k] ?? 0) !== (k === "gamma" ? 1 : 0)), k);
  assert.ok(cases.some(c => c.job.adjust.invert) && cases.some(c => c.job.adjust.curve));
  // every case burns something, and not everything
  for (const c of cases) {
    if (c.name.startsWith("exactly half grey, threshold")) continue; // all off: half grey is not below one half
    const { burn } = result(c); const on = burn.reduce((s, b) => s + b, 0); assert.ok(on > 0 && on < burn.length, c.name);
  }
});

test("answer from Rust: one byte per pixel or one 32-bit number per pixel", () => {
  const head = (kind: number, n: number) => { const b = new ArrayBuffer(16 + n); new Uint32Array(b, 0, 4).set([2, 2, kind, 0]); return b; };
  const bin = head(0, 4); new Uint8Array(bin, 16).set([0, 1, 1, 0]);
  assert.deepEqual(Array.from(decodeBurn(bin, 2, 2)), [0, 1, 1, 0]);
  const gray = head(1, 16); new Float32Array(gray, 16).set([0, 0.25, 1, 0.5]);
  assert.deepEqual(Array.from(decodeBurn(gray, 2, 2)), [0, 0.25, 1, 0.5]);
  assert.ok(decodeBurn(gray, 2, 2) instanceof Float32Array);
  assert.throws(() => decodeBurn(bin, 3, 2));
  assert.throws(() => decodeBurn(bin.slice(0, 18), 2, 2));
});

test("job for Rust: only numbers and names, nothing that JSON would change", () => {
  const adjust: Adjust = { black: 0.02, white: 1, gamma: 0.55, brightness: 0, contrast: 5, sharpen: 35, denoise: 0, invert: false, local: 35, curve: [[0, 0], [0.4, 0.6], [1, 1]] };
  const raster: RasterSettings = { method: "jarvis", threshold: 0.5, cell: 6, angle: 0 };
  assert.deepEqual(JSON.parse(rasterJob(10, 8, 20, 16, adjust, raster)!), { sw: 10, sh: 8, gw: 20, gh: 16, adjust, raster });
  assert.equal(rasterJob(10, 8, 20, 16, { ...adjust, gamma: NaN }, raster), null);
  assert.equal(rasterJob(10, 8, 20, 16, adjust, { ...raster, method: "jarvis ä" as never }), null);
  assert.equal(rasterJob(10, 8, 20, 16, { ...adjust, curve: [[0, 0], [Infinity, 1]] }, raster), null);
  assert.equal(rasterJob(10.5, 8, 20, 16, adjust, raster), null);
});

// Big comparison with your own picture (not in the repository): a folder with <name>.bmp (24 bit, uncompressed) and
// <name>.json = { gw, gh, adjust, raster }, then
//   IMGRASTER_COMPARE=/path/to/folder node --test tests/imgRasterRust.test.ts
//   cd src-tauri && IMGRASTER_COMPARE=/path/to/folder cargo test --release imgraster -- --ignored --nocapture
test("write the WebAssembly result for a local picture", { skip: !process.env.IMGRASTER_COMPARE }, () => {
  const folder = process.env.IMGRASTER_COMPARE!;
  for (const f of readdirSync(folder).filter(n => n.endsWith(".bmp"))) {
    const name = f.slice(0, -4), b = readFileSync(`${folder}/${f}`);
    const off = b.readUInt32LE(10), sw = b.readInt32LE(18), shRaw = b.readInt32LE(22), bpp = b.readUInt16LE(28), sh = Math.abs(shRaw);
    assert.ok(bpp === 24 || bpp === 32, "24 or 32 bit BMP");
    const rgba = new Uint8ClampedArray(sw * sh * 4), stride = Math.ceil((sw * bpp) / 32) * 4, bytes = bpp / 8;
    for (let y = 0; y < sh; y++) for (let x = 0; x < sw; x++) {
      const p = off + (shRaw > 0 ? sh - 1 - y : y) * stride + x * bytes, q = (y * sw + x) * 4;
      rgba[q] = b[p + 2]; rgba[q + 1] = b[p + 1]; rgba[q + 2] = b[p]; rgba[q + 3] = 255;
    }
    const base = toGray(rgba, sw * sh);
    const set = JSON.parse(readFileSync(`${folder}/${name}.json`, "utf8"));
    const job: Job = { sw, sh, gw: set.gw, gh: set.gh, adjust: set.adjust, raster: set.raster };
    writeFileSync(`${folder}/${name}.gray`, Buffer.from(base.buffer));
    const t0 = performance.now();
    const small = resample(base, sw, sh, job.gw, job.gh);
    const t1 = performance.now();
    const g = applyAdjust(small, job.gw, job.gh, job.adjust);
    const t2 = performance.now();
    const burn = rasterize(g, job.gw, job.gh, job.raster);
    const t3 = performance.now();
    let on = 0;
    for (let i = 0; i < burn.length; i++) if (burn[i] >= 0.5) on++;
    console.log(`${name}: ${sw} x ${sh} to ${job.gw} x ${job.gh} – resample ${(t1 - t0).toFixed(0)} ms, adjust ${(t2 - t1).toFixed(0)} ms, raster ${(t3 - t2).toFixed(0)} ms, total ${(t3 - t0).toFixed(0)} ms in WebAssembly`);
    writeFileSync(`${folder}/${name}.expected.json`, JSON.stringify({ job, gray: `${name}.gray`, resampled: fnv(small), adjusted: fnv(g), burn: fnv(burn), on }));
  }
});

// Removing the background moved from TypeScript to Rust (remove_background in imgraster.rs): the former code as the
// reference, the same pixels exactly
function oldRemoveBackground(g: Float32Array, w: number, h: number, tol: number): Float32Array {
  const out = g.slice();
  const border: number[] = [];
  for (let x = 0; x < w; x++) border.push(g[x], g[(h - 1) * w + x]);
  for (let y = 0; y < h; y++) border.push(g[y * w], g[y * w + w - 1]);
  border.sort((a, b) => a - b);
  const bg = border[border.length >> 1];
  const lim = (Math.max(0, Math.min(100, tol)) / 100) * 0.5;
  const seen = new Uint8Array(w * h);
  const stack: number[] = [];
  const push = (i: number) => { if (!seen[i] && Math.abs(g[i] - bg) <= lim) { seen[i] = 1; stack.push(i); } };
  for (let x = 0; x < w; x++) { push(x); push((h - 1) * w + x); }
  for (let y = 0; y < h; y++) { push(y * w); push(y * w + w - 1); }
  while (stack.length) {
    const i = stack.pop()!;
    out[i] = 1;
    const x = i % w, y = (i - x) / w;
    if (x > 0) push(i - 1);
    if (x < w - 1) push(i + 1);
    if (y > 0) push(i - w);
    if (y < h - 1) push(i + w);
  }
  return out;
}

test("removing the background (Rust) gives exactly the former result", () => {
  let n = 0, white = 0;
  for (const [w, h, seed] of [[1, 1, 3], [1, 9, 4], [9, 1, 5], [40, 30, 6], [123, 77, 7], [200, 150, 8]] as const) {
    const base = testImage(w, h, seed);
    // a frame of nearly white around the picture, so that something is background
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (x < w / 8 || y < h / 8 || x > w - w / 8 || y > h - h / 8) base[y * w + x] = 0.97 + ((x * 7 + y * 13) % 5) / 200;
    for (const tol of [0, 5, 12, 30, 60, 100, 150, -5, NaN]) {
      const got = removeBackground(base, w, h, tol), want = oldRemoveBackground(base, w, h, tol);
      assert.deepEqual(Array.from(got), Array.from(want), `${w}x${h} tol ${tol}`);
      white += got.reduce((s, v, i) => s + (v === 1 && base[i] !== 1 ? 1 : 0), 0);
      n++;
    }
  }
  assert.ok(n === 54 && white > 1000, `cases ${n}, whitened ${white}`);
});

// Gray from RGBA, the curve table, "auto improve" and the before/after figures moved to Rust (src-wasm/imgextra.rs,
// imgraster_info) on 5.12.2026. The former TypeScript is kept here as the reference: the answers must be exactly the same.
function oldToGray(data: Uint8ClampedArray, n: number): Float32Array {
  const g = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const a = data[i * 4 + 3] / 255;
    const y = (0.299 * data[i * 4] + 0.587 * data[i * 4 + 1] + 0.114 * data[i * 4 + 2]) / 255;
    g[i] = y * a + (1 - a);
  }
  return g;
}

function oldCurveLut(pts: number[][]): Float32Array {
  const p = pts.map(q => [Math.min(1, Math.max(0, q[0])), Math.min(1, Math.max(0, q[1]))]).sort((a, b) => a[0] - b[0]);
  const lut = new Float32Array(256);
  const n = p.length;
  if (n < 2) { for (let i = 0; i < 256; i++) lut[i] = i / 255; return lut; }
  const d: number[] = [], m: number[] = new Array(n).fill(0);
  for (let i = 0; i < n - 1; i++) d.push((p[i + 1][1] - p[i][1]) / Math.max(1e-6, p[i + 1][0] - p[i][0]));
  m[0] = d[0]; m[n - 1] = d[n - 2];
  for (let i = 1; i < n - 1; i++) m[i] = d[i - 1] * d[i] <= 0 ? 0 : (d[i - 1] + d[i]) / 2;
  for (let i = 0; i < n - 1; i++) {
    if (Math.abs(d[i]) < 1e-9) { m[i] = 0; m[i + 1] = 0; continue; }
    const a = m[i] / d[i], b = m[i + 1] / d[i], r = a * a + b * b;
    if (r > 9) { const k = 3 / Math.sqrt(r); m[i] = k * a * d[i]; m[i + 1] = k * b * d[i]; }
  }
  for (let k = 0; k < 256; k++) {
    const x = k / 255;
    let i = 0;
    while (i < n - 2 && x > p[i + 1][0]) i++;
    let y: number;
    if (x <= p[0][0]) y = p[0][1];
    else if (x >= p[n - 1][0]) y = p[n - 1][1];
    else {
      const h = p[i + 1][0] - p[i][0], t = (x - p[i][0]) / h, t2 = t * t, t3 = t2 * t;
      y = (2 * t3 - 3 * t2 + 1) * p[i][1] + (t3 - 2 * t2 + t) * h * m[i] + (-2 * t3 + 3 * t2) * p[i + 1][1] + (t3 - t2) * h * m[i + 1];
    }
    lut[k] = Math.min(1, Math.max(0, y));
  }
  return lut;
}

function oldAutoAdjust(g: Float32Array, base: Partial<Adjust> = {}, profile: "gentle" | "strong" = "gentle"): Adjust {
  const strong = profile === "strong";
  const hist = new Uint32Array(256);
  for (let i = 0; i < g.length; i++) hist[Math.min(255, Math.max(0, Math.round(g[i] * 255)))]++;
  const pct = (p: number) => { let n = 0; const want = p * g.length; for (let i = 0; i < 256; i++) { n += hist[i]; if (n >= want) return i / 255; } return 1; };
  // kräftig: mehr abschneiden (ganz dunkle/helle Ränder des Histogramms), behutsam: fast nichts
  let black = pct(strong ? 0.012 : 0.005), white = pct(strong ? 0.992 : 0.997);
  if (white - black < 0.1) { black = 0; white = 1; }
  const m = Math.min(0.95, Math.max(0.05, (pct(0.5) - black) / Math.max(0.02, white - black)));
  // Mittelton auf etwa 0,55 bringen (eine Laser-Gravur wirkt sonst schnell zu dunkel)
  const gamma = Math.min(2.2, Math.max(0.5, Math.log(m) / Math.log(0.55)));
  // flache Bilder (wenig Streuung) bekommen mehr lokalen Kontrast
  let s = 0, s2 = 0;
  for (let i = 0; i < g.length; i++) { s += g[i]; s2 += g[i] * g[i]; }
  const sd = Math.sqrt(Math.max(0, s2 / g.length - (s / g.length) ** 2));
  const flat = Math.min(1, Math.max(0, (0.25 - sd) / 0.15));
  const local = Math.round(strong ? 35 + 25 * flat : 15 + 15 * flat);
  return { ...NO_ADJUST, black: +black.toFixed(3), white: +white.toFixed(3), gamma: +gamma.toFixed(2),
    contrast: strong ? 5 : 0, sharpen: strong ? 35 : 20, local, ...base };
}

function oldStats(g: Float32Array, w: number, h: number): { mean: number; contrast: number; detail: number; clipped: number } {
  let s = 0, s2 = 0, clip = 0, grad = 0;
  for (let i = 0; i < g.length; i++) { s += g[i]; s2 += g[i] * g[i]; if (g[i] < 0.02 || g[i] > 0.98) clip++; }
  for (let y = 0; y < h - 1; y++) for (let x = 0; x < w - 1; x++) {
    const i = y * w + x;
    grad += Math.abs(g[i + 1] - g[i]) + Math.abs(g[i + w] - g[i]);
  }
  const mean = s / g.length;
  return { mean, contrast: Math.sqrt(Math.max(0, s2 / g.length - mean * mean)), detail: grad / Math.max(1, (w - 1) * (h - 1)), clipped: clip / g.length };
}

test("gray, curve table, auto improve and figures from Rust are exactly the former TypeScript", () => {
  let s = 12345;
  const rnd = () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
  for (const [w, h] of [[1, 1], [7, 5], [64, 48], [300, 211]]) {
    const rgba = new Uint8ClampedArray(w * h * 4);
    for (let i = 0; i < rgba.length; i++) rgba[i] = i % 4 === 3 && rnd() < 0.7 ? 255 : Math.floor(rnd() * 256);
    const a = toGray(rgba, w * h), b = oldToGray(rgba, w * h);
    assert.deepEqual(a, b, `gray ${w}x${h}`);
    // dumpfe, kontrastreiche und einfarbige Bilder
    for (const g of [a, a.map(v => 0.35 + 0.3 * v), a.map(() => 0.5), a.map(v => v * v)]) {
      for (const p of ["gentle", "strong"] as const) assert.deepEqual(autoAdjust(g, { invert: true }, p), oldAutoAdjust(g, { invert: true }, p), `auto ${p} ${w}x${h}`);
      assert.deepEqual(stats(g, w, h), oldStats(g, w, h), `stats ${w}x${h}`);
    }
  }
  const curves = [[], [[0, 0]], [[0, 0], [1, 1]], [[0, 0], [0.25, 0.18], [0.75, 0.84], [1, 1]], [[0, 0], [0.3, 0.42], [1, 1]], [[1, 0], [0, 1]],
    [[0, 0.2], [0.5, 0.5], [0.5, 0.9], [1.2, -0.1]], [[0, 0], [0.1, 0.9], [0.2, 0.1], [0.9, 0.95], [1, 1]]];
  for (let k = 0; k < 40; k++) { const n = 2 + Math.floor(rnd() * 5); curves.push(Array.from({ length: n }, () => [rnd(), rnd()])); }
  for (const c of curves) assert.deepEqual(curveLut(c), oldCurveLut(c), JSON.stringify(c));
  assert.ok(NO_ADJUST.gamma === 1);
});
