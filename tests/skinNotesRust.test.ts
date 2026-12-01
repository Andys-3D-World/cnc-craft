// Onion skin notes read back from a finished program: the answers of the former TypeScript (skinNotePatterns +
// skinFromGcode in src/onionSkin.ts) are pinned in tests/fixtures/skinnotes-cases.json.gz; `cargo test same_skin_notes`
// runs the same calls in Rust (onionskin.rs), and this test asks Rust (WebAssembly) for every call too.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/skinNotesRust.test.ts
import "./rustGen.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { rustNow } from "../src/wasm/rustNow.ts";
import * as O from "../src/onionSkin.ts";

const file = new URL("./fixtures/skinnotes-cases.json.gz", import.meta.url);
const LANGS = ["de", "en", "fr", "es", "it", "nl", "pl"];
const lang = (l: string) => JSON.parse(readFileSync(new URL(`../src/i18n/lang/${l}.json`, import.meta.url), "utf8")) as Record<string, string>;
const fill = (s: string, p: Record<string, string>) => s.replace(/\{(\w+)\}/g, (_, k) => p[k] ?? `{${k}}`);
// the same plain ASCII the G-code comments get (i18n.ts ascii) – enough for the built-in texts
const plain = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^\x20-\x7E]/g, "?").replace(/[()]/g, "");

function rnd(seed: number) {
  let s = seed >>> 0;
  return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; };
}

function cases(): [unknown[], unknown][] {
  const o = O as any;
  const out: [unknown[], unknown][] = [];
  const add = (lines: string[], notes: string[], cuts: string[]) =>
    out.push([["gcode", lines, notes, cuts], JSON.parse(JSON.stringify(o.skinFromGcode(lines, o.skinNotePatterns(notes, cuts))))]);
  const ds = LANGS.map(lang);
  const notes = ds.map(d => plain(d["gc.skin"])), cuts = ds.map(d => plain(d["gc.skinCut"]));
  const r = rnd(11);
  const nums = ["0.30", "6.00", "12", "0.5", "18.000", "1.", ".5", "0", "0.0", "-1", "1e2", "007", "3.14159", "1,5", "12.5.3", "99999.99", "0.05", " 2", "abc", ""];
  const pick = <T,>(a: T[]) => a[Math.floor(r() * a.length)];
  for (let k = 0; k < 160; k++) {
    const lines: string[] = ["G21", "G90"];
    const n = Math.floor(r() * 6);
    for (let i = 0; i < n; i++) {
      const d = pick(ds), h = pick(nums), t = pick(nums);
      const note = plain(fill(d["gc.skin"], { h, t }));
      const v = r();
      lines.push(v < 0.6 ? `(${note})` : v < 0.7 ? `(${note.toUpperCase()})` : v < 0.8 ? ` (${note})` : v < 0.9 ? `(xx ${note} yy)` : note);
      lines.push(`G1 Z-${(r() * 10).toFixed(3)} F300`);
      if (r() < 0.4) lines.push(`(${plain(fill(pick(ds)["gc.skinCut"], { n: pick(["1", "12", "x", "3.5", ""]) }))})`);
      if (r() < 0.2) lines.push(`(${plain(pick(ds)["gc.skinCutAll"] ?? "")})`);
    }
    if (r() < 0.3) lines.push("(tool: end mill, diameter 6.0 mm)", "(material 12 mm)", "");
    lines.push("M30");
    const which = r();
    add(lines, which < 0.7 ? notes : which < 0.85 ? notes.slice(1, 2) : [...notes, ...notes], which < 0.7 ? cuts : cuts.slice(0, 1));
  }
  // odd patterns: a custom language pack can say anything (special characters, other placeholders, no {t})
  const odd = ["skin {h}mm/{t}mm", "a.b {h} c*d {t}", "[x] {t} then {h}", "{h}{t}", "+ {h} ? {t} $", "skin {h} mm {who} material {t} mm", "only {h}", "no placeholders",
    "end {t} {h}", "x|y {h} {t}", "Haut {h} MM, Material {t} MM", "  spaced  {h}  {t}  ", "a\\b {h} {t}", "^start {h} {t}"];
  const oddCut = ["cut {n}", "--- cut {n} {m} ---", "cut*", "no number", "{n}"];
  for (const p of odd) {
    const lines = ["(" + fill(p, { h: "0.4", t: "8" }) + ")", "(" + fill(p, { h: "1.25", t: "20", who: "me" }) + ")", "(" + fill(p, { h: "abc", t: "8" }) + ")",
      "(" + fill(p.toLowerCase(), { h: "0.40", t: "8.0" }) + ")", "(cut 3)", "(--- cut 4 5 ---)", "(cut*)", "(12)", "M30"];
    add(lines, [p], oddCut);
    add(lines, [p, ...notes], [...oddCut, ...cuts]);
  }
  add([], notes, cuts);
  add(["(onion skin 0.3 mm, material 6 mm)"], [], cuts);
  add(["(cut onion skin)"], notes, []);
  // greedy numbers: the longest number wins, then the shortest gap
  add(["(onion skin 0.30.5 mm, material 6.00 mm)", "(onion skin 1.2 mm, material 3 mm, onion skin 2 mm, material 9 mm)", "(onion skin 00.5 mm, material 6 mm)"], notes, cuts);
  return out;
}

test("onion skin notes: pinned answers, and Rust gives the same", () => {
  const live = typeof (O as any).skinFromGcode === "function";
  if (live) {
    const out = JSON.stringify(cases()) + "\n";
    if (process.env.UPDATE_FIXTURES || !existsSync(file)) writeFileSync(file, gzipSync(out, { level: 9 }));
    assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – UPDATE_FIXTURES=1 after a wanted change");
  }
  const pinned = JSON.parse(gunzipSync(readFileSync(file)).toString()) as [unknown[], unknown][];
  assert.ok(pinned.length > 150, "cases: " + pinned.length);
  assert.ok(pinned.filter(c => c[1] !== null).length > 80, "too few programs with a skin");
  const r = rustNow<unknown[]>("skin_check", { calls: pinned.map(c => c[0]) });
  if ((r === null || r.every(x => x === null)) && live) return; // Rust's twin not built yet
  assert.ok(Array.isArray(r) && r.length === pinned.length, "no answer from Rust");
  const bad = pinned.flatMap(([c, want], i) => JSON.stringify(r![i]) === JSON.stringify(want) ? [] : [`${JSON.stringify(c).slice(0, 200)} → ${JSON.stringify(r![i])} want ${JSON.stringify(want)}`]);
  assert.deepEqual(bad.slice(0, 8), [], `${bad.length} differ`);
});
