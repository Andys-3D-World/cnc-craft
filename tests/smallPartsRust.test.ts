// Small parts are calculated only in Rust (src-tauri/src/smallparts.rs, here the WebAssembly build): labels with 0, 1 or
// 2 holes, key chains in every shape, photo frames in every style with and without hangers, also at the limits. The
// answers were pinned in fixtures/smallparts-cases.json.gz while TypeScript did it too and both were the same.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test small_parts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { KEY_SHAPES, FRAME_STYLES } from "../src/smallParts.ts";
import { near } from "./rustGen.ts";
import { rustNow } from "../src/wasm/rustNow.ts";

const file = new URL("./fixtures/smallparts-cases.json.gz", import.meta.url);
/** what the dialog gets from Rust (an error as { err }) */
const build = (kind: string, v: Record<string, any>) => rustNow("small_parts_check", { job: { kind, v } });
test("small parts: pinned result for Rust (smallparts-cases.json.gz)", () => {
  const cases: { name: string; job: { kind: string; v: Record<string, unknown> }; want: unknown }[] = [];
  const add = (name: string, kind: string, v: Record<string, unknown>) => {
    let want: unknown;
    want = JSON.parse(JSON.stringify(build(kind, v)));
    cases.push({ name, job: { kind, v }, want });
  };
  const label = { width: 80, height: 30, radius: 4, holeD: 4, holes: "1" };
  for (const holes of ["0", "1", "2"]) add(`label ${holes} holes`, "label", { ...label, holes });
  add("label sharp corners", "label", { ...label, radius: 0 });
  add("label round ends", "label", { ...label, radius: 30, holes: "2" });
  add("label big holes", "label", { ...label, holeD: 14, holes: "2" });
  add("label no hole size", "label", { ...label, holeD: 0 });
  add("label tiny", "label", { width: 10, height: 6, radius: 1, holeD: 2, holes: "2" });
  add("label odd", "label", { width: 63.7, height: 21.3, radius: 2.7, holeD: 3.3, holes: "1" });
  const key = { shape: "pill", width: 60, height: 20, holeD: 5, ring: 3 };
  for (const shape of KEY_SHAPES) for (const ring of [1, 3]) add(`keychain ${shape} ring ${ring}`, "keychain", { ...key, shape, ring });
  add("keychain big hole", "keychain", { ...key, holeD: 12 });
  add("keychain round small", "keychain", { ...key, shape: "round", width: 25 });
  add("keychain wide rect", "keychain", { ...key, shape: "rect", width: 90, height: 35 });
  const frame = { photoW: 100, photoH: 150, border: 20, overlap: 3, clear: 0.5, style: "plain", hanger: true };
  for (const style of FRAME_STYLES) for (const hanger of [true, false]) add(`frame ${style} ${hanger}`, "frame", { ...frame, style, hanger });
  add("frame thin border", "frame", { ...frame, border: 4 });
  add("frame big overlap", "frame", { ...frame, overlap: 12, style: "rounded" });
  add("frame small photo", "frame", { ...frame, photoW: 30, photoH: 20, style: "scallop", border: 9 });
  add("frame odd", "frame", { ...frame, photoW: 89, photoH: 127, border: 17.5, clear: 0.7, style: "scallop" });
  assert.ok(cases.length >= 25);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
