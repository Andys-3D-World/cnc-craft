// Shape of the rotary stock: the answers of the former TypeScript (src/rotaryStock.ts) are pinned in
// tests/fixtures/rotarystock-cases.json.gz and Rust (rotarystock.rs, WebAssembly "rotary_parts" / "stock") must give them.
// Numbers that are not finite travel as text ("NaN", "Infinity"). After a wanted change: UPDATE_FIXTURES=1 node --test …
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { rustNow } from "../src/wasm/rustNow.ts";
import * as R from "../src/rotaryStock.ts";

const file = new URL("./fixtures/rotarystock-cases.json.gz", import.meta.url);
const enc = (v: unknown): unknown => typeof v === "number" ? (Number.isFinite(v) ? v : String(v)) : Array.isArray(v) ? v.map(enc) : v && typeof v === "object" ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, enc(x)])) : v;

function cases(): [Record<string, unknown>, unknown][] {
  const r = R as any, out: [Record<string, unknown>, unknown][] = [];
  const base = { shape: "round", diameter: 40, width: 20, height: 40, sides: 6, flats: 30, d0: 40, d1: 20, coneLen: 100 };
  const stocks: any[] = [];
  for (const shape of ["round", "rect", "poly", "cone", "other"]) for (const v of [{}, { diameter: 12.7, width: 33.3, height: 17, sides: 3, flats: 21.5, d0: 10, d1: 60, coneLen: 0 },
    { sides: 12, flats: 50, width: 50, height: 50 }, { sides: 13.4, d0: 30, d1: 30, coneLen: 75.5 }, { sides: 2, flats: 0 }, { sides: 4.5, width: 0.1, height: 300, coneLen: -5 }, { diameter: NaN, sides: NaN }])
    stocks.push({ ...base, ...v, shape });
  for (const st of stocks) {
    const S = JSON.parse(JSON.stringify(st));   // NaN → null: Rust reads it as "no number" like JavaScript
    const call = (what: string, f: () => unknown, extra: Record<string, unknown> = {}) => { let v: unknown; try { v = enc(f()); } catch { v = { err: true } } out.push([{ what, stock: S, ...extra }, v]); };
    call("faces", () => r.faces(st)); call("perimeter", () => r.perimeter(st)); call("cornerRadius", () => r.cornerRadius(st));
    call("refRadius", () => r.refRadius(st)); call("minRadius", () => r.minRadius(st)); call("coneCenter", () => r.coneCenter(st));
    for (const along of [0, 25, 50.5, 100, 150, -10]) {
      call("coneRadius", () => r.coneRadius(st, along), { along });
      for (const n of [72, 8, 3]) call("sectionAt", () => r.sectionAt(st, along, n), { along, n });
      for (const phi of [0, 0.3, Math.PI / 4, 1, Math.PI, -2.5, 5]) call("surfaceRadius", () => r.surfaceRadius(st, along, phi), { along, phi });
    }
  }
  return out;
}

test("rotary stock: pinned answers, and Rust gives the same", () => {
  const live = typeof (R as any).sectionAt === "function" && !String((R as any).sectionAt).includes("stockNow");
  if (live) {
    const out = JSON.stringify(cases()) + "\n";
    if (process.env.UPDATE_FIXTURES || !existsSync(file)) writeFileSync(file, gzipSync(out, { level: 9 }));
    assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – UPDATE_FIXTURES=1 after a wanted change");
  }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [Record<string, unknown>, unknown][];
  assert.ok(pinned.length > 1000, "cases: " + pinned.length);
  const bad: string[] = [], loose: string[] = [];
  for (const [c, want] of pinned) {
    const got = rustNow("rotary_parts", { op: "stock", ...c });
    if (JSON.stringify(got) === JSON.stringify(want)) continue;
    // a polygon without a number of sides: the window's copy threw here, Rust gives "no number" (rotarystock.rs ref_radius)
    if (c.what === "refRadius" && JSON.stringify(want) === '{"err":true}' && got === "NaN") continue;
    // trigonometry in WebAssembly may differ from V8 in the last digit (see memory: libm) – only for these, to 1e-12
    const close = (a: any, b: any): boolean => typeof a === "number" && typeof b === "number" ? Math.abs(a - b) <= 1e-12 * Math.max(1, Math.abs(b))
      : Array.isArray(a) && Array.isArray(b) ? a.length === b.length && a.every((x, i) => close(x, b[i]))
      : a && b && typeof a === "object" && typeof b === "object" ? Object.keys(b).every(k => close(a[k], b[k])) : a === b;
    if (close(got, want)) loose.push(String(c.what)); else bad.push(`${JSON.stringify(c).slice(0, 140)} → ${JSON.stringify(got).slice(0, 120)} want ${JSON.stringify(want).slice(0, 120)}`);
  }
  assert.deepEqual(bad.slice(0, 8), [], `${bad.length} differ`);
  // the G-code uses minRadius: never only "close"
  assert.ok(!loose.includes("minRadius"), "minRadius must be exact");
  if (loose.length) console.log("last digit (trigonometry):", [...new Set(loose)].join(", "), loose.length);
});
