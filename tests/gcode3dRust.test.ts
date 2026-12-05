// 3D milling: the G-code text (head, tool list, tool change, layers, ramps, rotary sides, park) now comes from Rust
// (src-wasm/gcode3d.rs, command cam3d_gcode). The TypeScript gcode3dTs in src/cam3d.ts can't be loaded here (it pulls in
// the machine connection), so its answers were recorded in the browser preview (tests/fixtures/gcode3d-cases.json:
// SHA-256 + length of the G-code, the length/time estimate) – flat, rotary "wrap" and "index", gentle and steep ramps,
// missing feeds, a tool table, German and English texts, names with umlauts and brackets. Paths are rebuilt here.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { rustNowBin } from "../src/wasm/rustNow.ts";

interface P { kind: number; layer: number; top: number; pts: Float32Array; a?: number }
const fx = JSON.parse(readFileSync(new URL("./fixtures/gcode3d-cases.json", import.meta.url), "utf8"));

/** the same paths as in the browser recording: wavy rough layers, finish lines, one too short, one empty */
function paths(sides = 0): P[] {
  const out: P[] = [];
  for (let s = 0; s < Math.max(1, sides); s++) {
    for (let layer = 0; layer < 3; layer++) for (let r = 0; r < 4; r++) {
      const pts = new Float32Array(3 * 25);
      for (let i = 0; i < 25; i++) { pts[i * 3] = 2 + i * 1.37 + r * 0.01; pts[i * 3 + 1] = 3 + r * 2.5 + Math.sin(i / 3) * 0.7; pts[i * 3 + 2] = -1.1 * (layer + 1) - (i % 3 ? 0 : 0.0004); }
      out.push({ kind: 0, layer, top: layer === 0 ? 0 : -1.1 * layer + 0.123456789, pts, ...(sides ? { a: s * 360 / sides + 0.00004 } : {}) });
    }
    for (let r = 0; r < 5; r++) {
      const pts = new Float32Array(3 * 40);
      for (let i = 0; i < 40; i++) { pts[i * 3] = 1 + i * 0.77; pts[i * 3 + 1] = r * 1.9; pts[i * 3 + 2] = -0.5 - Math.cos(i / 5) * 2.3; }
      out.push({ kind: 1, layer: 0, top: -0.2, pts, ...(sides ? { a: s * 360 / sides } : {}) });
    }
  }
  out.push({ kind: 1, layer: 0, top: 0, pts: new Float32Array([1, 2, 3]) });
  out.push({ kind: 0, layer: 9, top: 0, pts: new Float32Array([]) });
  return out;
}

/** same layout as packGcode3d in src/cam3d.ts */
function pack(head: object, ps: P[]): Uint8Array {
  const h = new TextEncoder().encode(JSON.stringify(head));
  const size = ps.reduce((s, p) => s + 28 + p.pts.length * 4, 0);
  const buf = new Uint8Array(4 + h.length + size), dv = new DataView(buf.buffer);
  dv.setUint32(0, h.length, true);
  buf.set(h, 4);
  let o = 4 + h.length;
  for (const p of ps) {
    dv.setUint32(o, p.kind, true); dv.setUint32(o + 4, p.layer, true);
    dv.setFloat64(o + 8, p.top, true); dv.setFloat64(o + 16, p.a ?? NaN, true); dv.setUint32(o + 24, p.pts.length, true);
    o += 28;
    buf.set(new Uint8Array(p.pts.buffer), o);
    o += p.pts.length * 4;
  }
  return buf;
}

test("3D G-code from Rust equals the recorded window G-code", () => {
  for (const c of fx.cases) {
    const ps = paths(c.head.rotary === "index" ? 4 : 0);
    const lang = c.name.split(" ")[0];
    const body = pack({ ...c.head, texts: fx.texts[lang] }, ps);
    assert.equal(body.length - 4 - new DataView(body.buffer).getUint32(0, true), c.bodyLen, `${c.name}: same paths as recorded`);
    const r = rustNowBin("cam3d_gcode", body);
    assert.ok(r, `${c.name}: Rust answered`);
    const g = new TextDecoder().decode(r!.body);
    assert.equal(g.length, c.len, c.name);
    assert.equal(createHash("sha256").update(g).digest("hex"), c.sha, c.name);
    const s = rustNowBin("cam3d_gcode", pack({ ...c.head, stats: true }, ps));
    assert.deepEqual({ rough: s!.head.rough, finish: s!.head.finish, minutes: s!.head.minutes }, c.stats, `${c.name}: stats`);
  }
  assert.equal(fx.cases.length, 6);
});

test("3D G-code: broken path data is refused", () => {
  const ps = paths();
  const body = pack({ ...fx.cases[0].head, texts: fx.texts.en }, ps);
  assert.equal(rustNowBin("cam3d_gcode", body.subarray(0, body.length - 3)), null);
});
