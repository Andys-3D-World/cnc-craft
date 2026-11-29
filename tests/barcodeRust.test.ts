// Barcodes: TypeScript (src/editor/barcode.ts) and Rust (src-tauri/src/barcode.rs) must give the same bars.
// This test pins the TypeScript answers in tests/fixtures/barcode-cases.json.gz; `cargo test same_barcodes` compares.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/barcodeRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { code128, ean13 } from "../src/editor/barcode.ts";

const file = new URL("./fixtures/barcode-cases.json.gz", import.meta.url);

test("barcodes: pinned result for Rust (barcode-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const c128 = ["CNC Craft", "Hallo Welt!", "12", "1234", "123456", "12345", "1234567", "AB123456CD", "AB1234", "AB12345", "X1234567890Y",
    "0000", "9", "~ !\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}", "A".repeat(60), "A".repeat(61), "", "Größe", "tab\there", "12ab34cd5678"];
  for (const t of c128) cases.push({ name: `code128 ${JSON.stringify(t).slice(0, 30)}`, job: { kind: "code128", text: t }, want: JSON.parse(JSON.stringify(code128(t))) });
  const eans = ["400638133393", "4006381333931", "4006381333932", "590123412345", "0 12345 67890 5", "978-3-16-148410-0", "97831614841", "12345678901234",
    "abcdefghijkl", "000000000000", "999999999999", "١٢٣٤٥٦٧٨٩٠١٢", "4006381333931 "];
  for (const t of eans) cases.push({ name: `ean13 ${JSON.stringify(t)}`, job: { kind: "ean13", text: t }, want: JSON.parse(JSON.stringify(ean13(t))) });
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
