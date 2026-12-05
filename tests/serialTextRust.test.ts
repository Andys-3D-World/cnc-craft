// Serial numbers: reading the CSV, the values per copy and filling in the placeholders now happen in Rust
// (src-wasm/serialtext.rs, command serial_text). They must give exactly what the TypeScript versions in
// src/editor/serialText.ts give: random CSV text with every separator, quotes, line ends, blank rows, a byte order
// mark and non-ASCII text; templates with nested and broken braces, placeholders around the 40-unit limit (also
// with emoji, which count twice), names that only match without case, and names of Object's own methods.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import {
  parseCsv, parseCsvTs, fillIn, fillInTs, varsFor, varsForTs, placeholderNames, placeholderNamesTs, type Csv
} from "../src/editor/serialText.ts";

let seed = 11;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];
const word = (alpha: string[], max: number) => Array.from({ length: Math.floor(rnd() * max) }, () => pick(alpha)).join("");

const CSV_CHARS = ["a", "B", "7", " ", ";", ",", "\t", '"', '"', "\n", "\r\n", "\r", "ä", "😀", " ", "﻿", "x"];
const NAMES = ["n", "N", "Name", "name", "NAME", "Ort", "ort", "1", "2", "10", "ß", "SS", "Σ", "σ", "ΑΣ", "ας", "İ", "i̇", "K", "k",
  "constructor", "toString", "__proto__", "hasOwnProperty", " Name ", "😀", "a b", ""];

test("CSV from Rust equals the window's", () => {
  const cases = ["", "﻿", "a;b\n1;2", "﻿Name,Ort\r\n\"Müller, Hans\",\"Bad \"\"K\"\"\"\n\n , \nEva,Köln", "a\tb;c,d\n1\t2", "\"open quote\nnext;line", "x\r\ry\r\n\nz"];
  for (let k = 0; k < 3000; k++) cases.push((rnd() < 0.2 ? "﻿" : "") + word(CSV_CHARS, 60));
  for (const text of cases) {
    const r = rustNow<Csv>("serial_text", { op: "csv", text });
    assert.ok(r, "Rust answers");
    assert.deepEqual(r, parseCsvTs(text), JSON.stringify(text));
    assert.deepEqual(parseCsv(text), parseCsvTs(text));
  }
});

test("values per copy from Rust equal the window's", () => {
  for (let k = 0; k < 3000; k++) {
    const header = Array.from({ length: Math.floor(rnd() * 5) }, () => pick(NAMES).trim());
    const rows = Array.from({ length: Math.floor(rnd() * 4) }, () => Array.from({ length: Math.floor(rnd() * 6) }, () => word(["a", " ", "Ä", "😀", "\t"], 6)));
    const csv: Csv | null = rnd() < 0.2 ? null : { header, rows };
    const o = { start: Math.round((rnd() - 0.4) * pick([10, 1000, 1e7, 1e22])), step: Math.round((rnd() - 0.3) * pick([1, 10, 1e6])), digits: Math.floor(rnd() * 13) };
    const i = Math.floor(rnd() * 5);
    const want = varsForTs(i, o, csv);
    const r = rustNow<Record<string, string>>("serial_text", { op: "vars", i, ...o, header: csv?.header ?? [], row: csv?.rows[i] ?? null });
    assert.ok(r, "Rust answers");
    assert.deepEqual(r, want);
    assert.deepEqual(Object.keys(r), Object.keys(want), "same order of names");
    assert.deepEqual(varsFor(i, o, csv), want);
  }
});

test("filled-in text and placeholder names from Rust equal the window's", () => {
  const TPL = ["{", "}", "{n}", "{ name }", "\n", " ", "x", "😀", "{{", "}}", "Nr. ", "-", "{1}", "{" + "a".repeat(39) + "}", "{" + "a".repeat(40) + "}",
    "{" + "a".repeat(41) + "}", "{" + "a".repeat(38) + "😀}", "{" + "a".repeat(39) + "😀}", "\r"];
  const templates: string[] = ["", "{}", "{n}{N}{ n }", "{constructor} {toString} {__proto__} {hasOwnProperty}", "{a\nb}", "{{n}}"];
  for (let k = 0; k < 3000; k++) {
    templates.push(word([...TPL, ...NAMES.map(n => "{" + n + "}")], 14));
  }
  for (const text of templates) {
    const vars: Record<string, string> = {};
    for (let j = Math.floor(rnd() * 6); j > 0; j--) {
      const name = pick(NAMES);
      if (name !== "__proto__") vars[name] = word(["v", "😀", " ", "{n}", "$&", "$1"], 5);
    }
    const r = rustNow<{ s: string }>("serial_text", { op: "fill", text, vars });
    assert.ok(r, "Rust answers");
    assert.equal(r.s, fillInTs(text, vars), JSON.stringify({ text, vars }));
    assert.equal(fillIn(text, vars), fillInTs(text, vars));
  }
  for (let k = 0; k < templates.length; k += 3) {
    const texts = templates.slice(k, k + 3);
    const r = rustNow<string[]>("serial_text", { op: "names", texts });
    assert.deepEqual(r, placeholderNamesTs(texts));
    assert.deepEqual(placeholderNames(texts), placeholderNamesTs(texts));
  }
});

test("own names only: {constructor} stays as it is", () => {
  assert.equal(fillInTs("{constructor}-{n}", { n: "1" }), "{constructor}-1");
  assert.equal(fillIn("{constructor}-{n}", { n: "1" }), "{constructor}-1");
});
