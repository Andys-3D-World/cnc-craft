// Linked copies are kept in step only in Rust (linkedcopies.rs as WebAssembly, src/editor/linkRust.ts). Long texts
// (image data, fonts) and numbers that are none go to Rust as placeholders and come back. This test runs the pinned
// cases (fixtures/linkedcopies-cases.json.gz) through those wrappers – once as they are and once with long texts added
// to shapes (then only the fingerprint link.h may differ, it covers the added field) – and checks that the same text
// always gets the same placeholder, so the fingerprint stays the same from one edit to the next. The pinned cases were
// recorded when TypeScript (linkedCopies.ts syncLinks …, removed 1.12.2026) still kept copies in step too.
import "./rustGen.ts";
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { syncChecked, refreshChecked, relinkChecked, cleanChecked, Holder } from "../src/editor/linkRust.ts";
import { rustNow } from "../src/wasm/rustNow.ts";
import { near } from "./rustGen.ts";
const all = JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/linkedcopies-cases.json.gz", import.meta.url))).toString());
const clone = (v: any) => JSON.parse(JSON.stringify(v));
const diff = (a: any, b: any, at = "", skipH = false): string | null => { if (skipH && at.endsWith(".link.h")) return null; if (typeof a !== typeof b || Array.isArray(a) !== Array.isArray(b)) return `${at}: ${JSON.stringify(a)?.slice(0,80)} vs ${JSON.stringify(b)?.slice(0,80)}`; if (a && typeof a === "object") { for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) { const d = diff(a[k], b[k], at + "." + k, skipH); if (d) return d; } return null; } return (a === b || (Number.isNaN(a) && Number.isNaN(b))) ? null : `${at}: ${a} vs ${b}`; };
// put a long image text and a long font into some shapes (same text everywhere it appears) – must not change anything
const BIG = "data:image/png;base64," + "QUJD".repeat(5000), BIG2 = "x".repeat(800);
const dress = (v: any): any => { const c = clone(v); const walk = (x: any) => { if (Array.isArray(x)) x.forEach(walk); else if (x && typeof x === "object") { if (typeof x.id === "string" && x.id.length % 3 === 0) { x.big = BIG; x.font = BIG2; } Object.values(x).forEach(walk); } }; walk(c); return c; };
test("linked copies through placeholders give the pinned answers", () => {
  let n = 0;
  for (const c of all.syncs) {
    for (const d of [false, true]) {
      const f = d ? dress : clone, shapes = f(c.job.shapes), r = syncChecked(shapes, JSON.stringify(f(c.job.before)), f(c.job.others));
      assert.deepEqual(r, c.want.res, `res ${n}`); { const e = diff(shapes, f(c.want.shapes), "", d); assert.equal(e, null, `sync ${n} dressed=${d}`); } n++;
    }
  }
  for (const c of all.refreshes) {
    const lists = clone(c.job.lists); const list = c.job.same >= 0 ? lists[c.job.same] : clone(c.job.list);
    assert.equal(refreshChecked(list, lists), c.want.changed); assert.equal(diff(list, c.want.list), null, "refresh"); n++;
  }
  for (const c of all.relinks) {
    const lists = clone(c.job.lists); let k = 0; relinkChecked(lists, clone(c.job.oldParts), clone(c.job.made), () => c.job.ids[k++] ?? "extra" + k);
    assert.equal(diff(lists, c.want), null, "relink"); n++;
  }
  { const l = clone(all.clean.job.list); cleanChecked(l); assert.deepEqual(l, all.clean.want); n++; }
  // fingerprint, settings key and control points of shapes (link_check "stamp")
  near(rustNow("link_check", { job: all.stamps.job }), all.stamps.want, "stamps");
  const h = new Holder(), v = { a: NaN, b: Infinity, c: -Infinity, d: BIG, e: "\u0000cnc:s0", f: [BIG, 1] };
  assert.deepEqual(h.unpack(h.pack(v)), v);
  assert.equal(JSON.stringify(new Holder().pack({ x: 1, d: BIG })), JSON.stringify(new Holder().pack([BIG]).length ? new Holder().pack({ x: 1, d: BIG }) : 0), "same mark in every job");
  assert.equal(new Holder().pack([BIG])[0], new Holder().pack([BIG2, BIG])[1]);
  assert.ok(n >= 200, String(n));
});
