// REFERENCE OF "INCH INSIDE TRANSLATED TEXTS" for the twin test of the native trial app (native/src/unittpl.rs).
// The app's t() (src/i18n/i18n.ts) runs every message template through unitTemplate (src/units.ts) when inch is chosen.
// Cases: every text of the 7 language files that has a placeholder and "mm", with fixed parameter values per text (plain
// numbers, a decimal comma, a word), plus hand-made edge cases.
//
//   node native/tests/unittpl-fixtures.ts   → native/tests/fixtures/unittpl-twins.json; `cd native && cargo test --release unittpl`
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { unitTemplate } from "../../src/units.ts";

const LANGS = ["de", "en", "fr", "es", "it", "nl", "pl"];
const VALUES = ["600", "12,5", "3", "0", "-1.25", "0.1", "abc", "25.4", "1000", "7"];
const out: { tpl: string; params: Record<string, string>; inch: string }[] = [];
const seen = new Set<string>();
let k = 0;
for (const l of LANGS) {
  const dict = JSON.parse(readFileSync(fileURLToPath(new URL(`../../src/i18n/lang/${l}.json`, import.meta.url)), "utf8"));
  for (const tpl of Object.values(dict) as string[]) {
    if (typeof tpl !== "string" || !tpl.includes("mm") || !tpl.includes("{") || seen.has(tpl)) continue;
    seen.add(tpl);
    const names = Array.from(new Set(Array.from(tpl.matchAll(/\{(\w+)\}/g)).map(m => m[1])));
    for (let v = 0; v < 1; v++) {
      const params: Record<string, string> = {};
      names.forEach((n, i) => { params[n] = VALUES[(k + i + v * 3) % VALUES.length]; });
      out.push({ tpl, params, inch: unitTemplate(tpl, params, "in") });
    }
    k++;
  }
}
const HAND: [string, Record<string, string>][] = [
  ["{w} × {h} mm", { w: "600", h: "400" }],
  ["{w} × {h} × {z} mm", { w: "600", h: "400", z: "5" }],
  ["a × {h} mm", { h: "400" }],
  ["{a}-{b} mm", { a: "1", b: "2" }],
  ["3-{b} mm", { b: "2" }],
  ["X {x} mm, Ø{d}mm/min", { x: "10", d: "6" }],
  ["{f} mm/Zahn and {g} mm² and {h} mmHg {i} mm/s²", { f: "0,05", g: "2", h: "3", i: "4" }],
  ["{a} … {b} mm/min", { a: "100", b: "2000" }],
  ["{a} x {b} mm", { a: "100", b: "abc" }],
  ["Breite {w} mm über {x}mm/s.", { w: "12.70", x: "−3" }],
  ["z. B. 0,2 mm {n} mm", { n: "+7" }],
  ["{w} mm", {}],
  ["{w} mm/pass", { w: "1.5" }],
  ["ab{w} mm {v}mm_x", { w: "1", v: "2" }],
];
for (const [tpl, params] of HAND) out.push({ tpl, params, inch: unitTemplate(tpl, params, "in") });
writeFileSync(fileURLToPath(new URL("./fixtures/unittpl-twins.json", import.meta.url)), "[\n" + out.map(c => JSON.stringify(c)).join(",\n") + "\n]\n");
console.log(out.length, "cases,", out.filter(c => c.inch !== c.tpl).length, "changed");
