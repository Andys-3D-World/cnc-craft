// SVG files are read only in Rust (src-wasm/svgdoc.rs, command svg_doc): an own strict XML reader and the walk through
// the elements that src/importers/svgImport.ts did with the browser's DOMParser before. The cases in
// fixtures/svgdoc-pinned.json.gz were written once from that former reader (units and viewBox, transforms, Inkscape
// layers, <use> and <symbol>, duplicate ids, use loops and a use bomb, Illustrator entities, broken XML of many kinds);
// this test checks that Rust gives the same shapes (a checksum over every point to 6 decimals), warnings and info.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { rustNowBin } from "../src/wasm/rustNow.ts";
import { svgResult } from "../src/importers/svgImport.ts";
import type { ImportResult } from "../src/importers/common.ts";

const fix = JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/svgdoc-pinned.json.gz", import.meta.url))).toString()) as
  { lang: string; cases: { name: string; text: string; want: unknown }[] };
const lang = JSON.parse(readFileSync(new URL(`../src/i18n/lang/${fix.lang}.json`, import.meta.url), "utf8")) as Record<string, string>;
const tr = (k: string, p: Record<string, string | number> = {}) => (lang[k] ?? k).replace(/\{(\w+)\}/g, (_, n) => String(p[n] ?? ""));

/** the same summary as in the maker of the fixture */
function summary(r: ImportResult) {
  const fnv = (s: string) => { let h = 0x811c9dc5; for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193) >>> 0; return h; };
  const f = (v: unknown) => (typeof v === "number" ? v.toFixed(6) : String(v));
  return {
    paths: r.paths.map(p => ({ n: p.pts.length, closed: p.closed, keys: p.keys ?? null, layer: p.layer ?? null, h: fnv(p.pts.map(q => f(q.x) + "," + f(q.y)).join(";")) })),
    circles: r.circles.map(c => ({ c: [f(c.cx), f(c.cy), f(c.r)].join(","), keys: c.keys ?? null, layer: c.layer ?? null })),
    warnings: r.warnings, info: r.info,
  };
}
function read(text: string): unknown {
  const r = rustNowBin("svg_doc", new TextEncoder().encode(text));
  assert.ok(r, "no answer from Rust");
  try { return summary(svgResult(r.head, r.body, tr)); }
  catch (e) { return { error: e instanceof Error ? e.message : String(e) }; }
}

test("SVG: Rust reads every pinned case like the former browser reader", () => {
  assert.ok(fix.cases.length >= 70);
  const bad: string[] = [];
  for (const c of fix.cases) {
    const got = read(c.text);
    try { assert.deepEqual(got, c.want); } catch { bad.push(`${c.name}\n  got  ${JSON.stringify(got).slice(0, 400)}\n  want ${JSON.stringify(c.want).slice(0, 400)}`); }
  }
  assert.equal(bad.length, 0, bad.join("\n"));
});

test("SVG: entities, deep nesting and big files", () => {
  const svg = (inner: string) => `<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10">${inner}</svg>`;
  // an entity that holds markup is read as part of the file
  const ent = read(`<!DOCTYPE svg [<!ENTITY dot "<circle cx='1' cy='1' r='1'/>">]>` + svg("&dot;&dot;")) as any;
  assert.equal(ent.circles.length, 2);
  // billion laughs: refused instead of filling the memory
  let dt = `<!ENTITY a0 "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx">`;
  for (let i = 1; i < 10; i++) dt += `<!ENTITY a${i} "${`&a${i - 1};`.repeat(10)}">`;
  assert.ok("error" in (read(`<!DOCTYPE svg [${dt}]>` + svg(`<g id="&a9;"/>`)) as any));
  // nesting far deeper than any drawing: no crash, the shapes below the limit are kept
  const deep = read(svg("<g>".repeat(5000) + `<circle r="1"/>` + "</g>".repeat(5000) + `<circle r="2"/>`)) as any;
  assert.equal(deep.circles.length, 1);
  // a file with many shapes
  const many = read(svg(`<path d="M0 0 L1 1"/>`.repeat(20000))) as any;
  assert.equal(many.paths.length, 20000);
  // an external DTD: unknown entities are left out like in the browser
  assert.ok(!("error" in (read(`<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">` + svg("<title>a&nbsp;b</title>")) as any)));
});
