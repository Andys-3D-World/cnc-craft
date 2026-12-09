// Serial numbers: reading the CSV, the values per copy and filling in the placeholders now happen in Rust
// (src-wasm/serialtext.rs, command serial_text). They must give exactly what the former TypeScript versions gave (pinned in
// fixtures/serial*-pinned.json.gz): random CSV text with every separator, quotes, line ends, blank rows, a byte order
// mark and non-ASCII text; templates with nested and broken braces, placeholders around the 40-unit limit (also
// with emoji, which count twice), names that only match without case, and names of Object's own methods.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { fillIn, varsFor, type Csv } from "../src/editor/serialText.ts";
import { pinned } from "./pinned.ts";
import { parseCsv, placeholderNames } from "./camParts.ts";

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
  const P = pinned("serialcsv");
  for (const { text, want } of P) {
    const r = rustNow<Csv>("serial_text", { op: "csv", text });
    assert.ok(r, "Rust answers");
    assert.deepEqual(r, want, JSON.stringify(text));
    assert.deepEqual(parseCsv(text), want);
  }
});

test("values per copy from Rust equal the window's", () => {
  type C = { i: number; o: { start: number; step: number; digits: number }; csv: Csv | null; want: Record<string, string>; keys: string[] };
  const P = pinned<C[]>("serialvars");
  for (const { i, o, csv, want, keys } of P) {
    const r = rustNow<Record<string, string>>("serial_text", { op: "vars", i, ...o, header: csv?.header ?? [], row: csv?.rows[i] ?? null });
    assert.ok(r, "Rust answers");
    assert.deepEqual(r, want);
    assert.deepEqual(Object.keys(r), keys, "same order of names");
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
  const P = pinned("serialfill");
  for (const { text, vars, want } of P.fills) {
    const r = rustNow<{ s: string }>("serial_text", { op: "fill", text, vars });
    assert.ok(r, "Rust answers");
    assert.equal(r.s, want, JSON.stringify({ text, vars }));
    assert.equal(fillIn(text, vars), want);
  }
  for (const { texts, want } of P.names) {
    assert.deepEqual(rustNow<string[]>("serial_text", { op: "names", texts }), want);
    assert.deepEqual(placeholderNames(texts), want);
  }
});

test("own names only: {constructor} stays as it is", () => {
  assert.equal(fillIn("{constructor}-{n}", { n: "1" }), "{constructor}-1");
});
