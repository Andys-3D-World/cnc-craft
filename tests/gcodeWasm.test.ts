// The G-code of the shapes (mill, laser, plasma) from Rust as WebAssembly: the same fixtures as `cargo test` in
// millgcode.rs / lasergcode.rs / plasmagcode.rs, with the same rules. The browser preview and the tests use this build,
// the app uses the native one – both must give the same program.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync, inflateSync } from "node:zlib";
import { loadRustNow, rustNow, rustNowBin } from "../src/wasm/rustNow.ts";

assert.ok(await loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm – npm test builds it");

const cases = (name: string): any[] => JSON.parse(gunzipSync(readFileSync(new URL(`./fixtures/${name}-cases.json.gz`, import.meta.url))).toString("utf8"));

/** same letter, number at most 0.001 apart (millgcode.rs nearly_same) */
function nearlySame(a: string, b: string): boolean {
  const x = a.split(" "), y = b.split(" ");
  if (x.length !== y.length) return false;
  return x.every((p, i) => {
    const q = y[i];
    if (p === q) return true;
    if (!p || !q || p[0] !== q[0] || !/[A-Za-z]/.test(p[0])) return false;
    const u = Number(p.slice(1)), v = Number(q.slice(1));
    return Number.isFinite(u) && Number.isFinite(v) && Math.abs(u - v) <= 0.0011;
  });
}

const canon = (v: unknown): unknown =>
  Array.isArray(v) ? v.map(canon) : v && typeof v === "object" ? Object.fromEntries(Object.keys(v).sort().map(k => [k, canon((v as any)[k])])) : v;

test("mill G-code from WebAssembly: the same as the cargo fixtures (millgcode-cases)", () => {
  const all = cases("millgcode");
  assert.ok(all.length >= 20);
  let lines = 0, near = 0;
  for (const c of all) {
    const r = rustNow<{ gcode: string; warnings: { text: string }[]; threads: unknown[]; sectionTools: (number | null)[] }>("millgcode_make", { job: c.job });
    assert.ok(r, `${c.name}: no answer`);
    const got = r.gcode.split("\n");
    let want = (c.gcode as string).split("\n");
    // Mittelgang nach den V-Carve-Ringen (flache Spitze, Issue #32) braucht die Mittellinie (boostvoronoi), die es im
    // WebAssembly nicht gibt: dort fehlt dieser Block, der Rest muss gleich sein
    const fin = want.indexOf("(gc.vfinish)");
    if (fin >= 0 && !got.includes("(gc.vfinish)")) want = [...want.slice(0, fin), ...want.slice(fin + want.length - got.length)];
    assert.equal(got.length, want.length, `${c.name}: number of lines`);
    let n = 0;
    got.forEach((g, i) => {
      if (g === want[i]) return;
      assert.ok(nearlySame(g, want[i]), `${c.name}: line ${i + 1}\n  Rust:   ${g}\n  cam.ts: ${want[i]}`);
      n++;
    });
    assert.ok(n * 300 <= Math.max(want.length, 300), `${c.name}: ${n} lines differ by a thousandth`);
    assert.deepEqual(r.warnings.map(w => w.text), c.side.warnings, `${c.name}: warnings`);
    assert.deepEqual(canon(r.threads), canon(c.side.threads), `${c.name}: threads`);
    assert.deepEqual(r.sectionTools, c.side.sectionTools, `${c.name}: tools per section`);
    lines += want.length; near += n;
  }
  assert.ok(lines > 1000 && near * 300 <= lines, `${near} of ${lines} lines differ by a thousandth`);
});

test("laser G-code from WebAssembly: line for line the same as the cargo fixtures (lasergcode-cases, with images)", () => {
  const all = cases("lasergcode");
  assert.ok(all.length >= 40);
  let images = 0;
  for (const c of all) {
    const json = new TextEncoder().encode(JSON.stringify(c.job));
    const px = c.data ? new Uint8Array(inflateSync(Buffer.from(c.data, "base64"))) : new Uint8Array(0);
    if (c.data) images += c.job.layers.reduce((n: number, l: any) => n + l.images.length, 0);
    const body = new Uint8Array(4 + json.length + px.length);
    new DataView(body.buffer).setUint32(0, json.length, true);
    body.set(json, 4); body.set(px, 4 + json.length);
    const r = rustNowBin("laser_generate", body);
    assert.ok(r, `${c.name}: no answer`);
    assert.equal(r.head.gcode, c.gcode, `${c.name}: G-code`);
    assert.deepEqual(r.head.warnings.map((w: any) => w.text), c.warnings, `${c.name}: warnings`);
  }
  assert.ok(images >= 10, `only ${images} images`);
});

test("plasma G-code from WebAssembly: line for line the same as the cargo fixtures (plasmagcode-cases)", () => {
  const all = cases("plasmagcode");
  assert.ok(all.length >= 30);
  for (const c of all) {
    const r = rustNow<{ gcode: string | null; warnings: { text: string }[] }>("plasma_generate", { job: c.job });
    assert.ok(r, `${c.name}: no answer`);
    assert.equal(r.gcode, c.gcode ?? null, `${c.name}: G-code`);
    assert.deepEqual(r.warnings.map(w => w.text), c.warnings, `${c.name}: warnings`);
  }
});

test("lathe G-code from WebAssembly: line for line the same as the cargo fixtures (lathe-cases)", () => {
  const all = cases("lathe");
  assert.ok(all.length >= 30);
  for (const c of all) {
    const r = rustNow<{ gcode: string | null; issues: { code: string; op: number; v?: number | null; hard: boolean }[]; runs: number }>("lathe_generate", { job: c.job });
    assert.ok(r, `${c.name}: no answer`);
    assert.equal(r.gcode, c.gcode ?? null, `${c.name}: G-code`);
    assert.equal(r.runs, c.runs, `${c.name}: runs`);
    assert.deepEqual(r.issues.map(i => [i.code, i.op, i.v ?? null, i.hard]), c.issues.map((i: any) => [i.code, i.op, i.v ?? null, i.hard]), `${c.name}: issues`);
  }
});
