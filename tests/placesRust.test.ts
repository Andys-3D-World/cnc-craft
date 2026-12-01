// Fixed clamping places: TypeScript (src/places.ts) and Rust (src-tauri/src/places.rs) must clean the stored list and work out
// corners, the zero point, the G10 text, the offset, the vise jaws and why zeroing is blocked the same way. This test pins the
// TypeScript answers in tests/fixtures/places-cases.json.gz; `cargo test same_places` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/placesRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { CORNERS, type Place } from "../src/places.ts";
import { cleanPlaces } from "./camParts.ts";
import { rustNow } from "../src/wasm/rustNow.ts";

const file = new URL("./fixtures/places-cases.json.gz", import.meta.url);
const copy = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));
// the window's copy is gone (only Rust): each pinned answer stays, and Rust (WebAssembly) must give it here too
const pinned = new Map<string, unknown>((JSON.parse(gunzipSync(readFileSync(file)).toString()) as { job: unknown; want: unknown }[]).map(c => [JSON.stringify(c.job), c.want]));
function fromPin(job: unknown): unknown {
  const k = JSON.stringify(job);
  assert.ok(pinned.has(k), "no pinned answer: " + k.slice(0, 80));
  assert.deepEqual(rustNow("places_check", { job }), pinned.get(k), k.slice(0, 80));
  return pinned.get(k);
}

const ok = (over: Record<string, unknown> = {}) => ({ id: "p1", name: "Anschlag links", mode: "mill", machine: "m1|Fräse", x: 12.5, y: -300, corner: "bl", wcs: "G54",
  kind: "stop", clamp: "y", jawW: 100, jawD: 20, jawOff: 0, jawZ: -5, ...over });

test("fixed places: pinned result for Rust (places-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const clean = (name: string, raw: unknown) => cases.push({ name: "clean: " + name, job: { op: "clean", raw: copy(raw) }, want: fromPin({ op: "clean", raw: copy(raw) }) });

  clean("three good ones", [ok(), ok({ id: "p2", name: "Schraubstock", kind: "vise", clamp: "x", corner: "tr", mode: "laser" }), ok({ id: "p_3-x", mode: "plasma", corner: "tl" })]);
  clean("not a list", { a: 1 });
  clean("null", null);
  clean("odd entries", [null, 5, "x", [], {}, true, ok({ id: "good" })]);
  clean("names", [ok({ id: "a", name: "   " }), ok({ id: "b", name: " \u0001Tab\tName\n " }), ok({ id: "c", name: "x".repeat(60) }),
    ok({ id: "d", name: 5 }), ok({ id: "e", name: "ÄÖÜ äöü 😀 Platz" }), ok({ id: "f", name: "  Leer " })]);
  clean("coordinates", [ok({ id: "a", x: 20000 }), ok({ id: "b", x: 20000.01 }), ok({ id: "c", y: -20000 }), ok({ id: "d", y: -20001 }), ok({ id: "e", x: "5" }),
    ok({ id: "f", y: null }), ok({ id: "g", x: true }), ok({ id: "h", x: 0, y: 0 })]);
  clean("mode and corner", [ok({ id: "a", mode: "lathe" }), ok({ id: "b", mode: "MILL" }), ok({ id: "c", corner: "lb" }), ok({ id: "d", corner: "br" }),
    ok({ id: "e", corner: null })]);
  clean("ids", [ok({ id: "" }), ok({ id: "a b" }), ok({ id: "ä" }), ok({ id: "x".repeat(40) }), ok({ id: "y".repeat(41) }), ok({ id: 7 }), ok({ id: "A-Z_09" })]);
  clean("machine, wcs, kind, clamp", [ok({ id: "a", machine: "m".repeat(250) }), ok({ id: "b", machine: 5 }), ok({ id: "c", wcs: "G59" }), ok({ id: "d", wcs: "G53" }),
    ok({ id: "e", wcs: "g55" }), ok({ id: "f", kind: "vise" }), ok({ id: "g", kind: "VISE" }), ok({ id: "h", clamp: "x" }), ok({ id: "i", clamp: "z" })]);
  clean("jaw values", [ok({ id: "a", jawW: 1, jawD: 500, jawOff: -1000, jawZ: 500 }), ok({ id: "b", jawW: 0.5, jawD: 501, jawOff: 1000.5, jawZ: -501 }),
    ok({ id: "c", jawW: "50", jawD: null, jawOff: true, jawZ: undefined }), ok({ id: "d", jawW: 2000, jawD: 1, jawOff: 0, jawZ: -500 }),
    ok({ id: "e", jawW: 2000.5, jawD: 0.75 })]);
  clean("doubles: the first wins", [ok({ id: "same", name: "first" }), ok({ id: "same", name: "second" }), ok({ id: "other" })]);
  clean("more than 40", Array.from({ length: 50 }, (_, i) => ok({ id: "p" + i, name: "Platz " + i })));
  clean("40 good after bad ones", [...Array.from({ length: 5 }, () => ({ id: "bad" })), ...Array.from({ length: 45 }, (_, i) => ok({ id: "q" + i }))]);

  const calc = (name: string, place: Place, stock: { x: number; y: number; w: number; h: number }, current: { x: number; y: number }, mpos: { x: number; y: number },
    block: Record<string, boolean> = {}) => {
    const b = { connected: true, grbl: true, rotary: false, back: false, locked: false, homed: true, inches: false, ...block };
    cases.push({ name: "calc: " + name, job: copy({ op: "calc", place, stock, current, mpos, block: b }), want: fromPin(copy({ op: "calc", place, stock, current, mpos, block: b })) });
  };
  const P = (over: Record<string, unknown>) => cleanPlaces([ok(over)])[0] as Place;
  const stock = { x: 0, y: 0, w: 120, h: 80 };
  for (const corner of CORNERS) for (const kind of ["stop", "vise"]) for (const clamp of ["x", "y"]) {
    calc(`${corner} ${kind} clamp ${clamp}`, P({ corner, kind, clamp, x: -250.25, y: -180.5, jawOff: 3, jawW: 90, jawD: 15 }), { x: 5, y: -10, w: 120.4, h: 79.6 },
      { x: -260, y: -175 }, { x: -100.123, y: -50.9876 });
  }
  calc("zero matches", P({}), stock, { x: 12.5, y: -300 }, { x: 0, y: 0 });
  calc("zero 0.02 off", P({}), stock, { x: 12.52, y: -300 }, { x: 1, y: 1 });
  calc("zero exactly 0.02 off", P({ x: 10, y: 10 }), { x: 10, y: 10, w: 50, h: 50 }, { x: 0.02, y: -0.02 }, { x: 1, y: 1 });
  calc("zero 0.021 off", P({}), stock, { x: 12.5, y: -300.021 }, { x: 1, y: 1 });
  calc("command near zero", P({}), stock, { x: 0, y: 0 }, { x: 12.5004, y: -300.0004 });
  calc("command rounding", P({}), stock, { x: 0, y: 0 }, { x: 13.5005, y: -299.0005 });
  calc("command just over half a thousandth", P({}), stock, { x: 0, y: 0 }, { x: 12.5006, y: -299.99949 });
  calc("negative jaw offset", P({ kind: "vise", corner: "br", jawOff: -7.5 }), stock, { x: 0, y: 0 }, { x: 0, y: 0 });
  calc("big numbers", P({ x: 19999.999, y: -19999.999, corner: "tr" }), { x: -5000, y: 3000, w: 4000.5, h: 2500.25 }, { x: 1e4, y: -1e4 }, { x: 1234.5678, y: -8765.4321 });
  for (const [why, b] of [["not connected", { connected: false, grbl: false }], ["not grbl", { grbl: false }], ["rotary", { rotary: true, back: true }], ["back side", { back: true }],
    ["busy", { locked: true, homed: false }], ["not homed", { homed: false, inches: true }], ["inches", { inches: true }]] as [string, Record<string, boolean>][]) {
    calc("blocked: " + why, P({}), stock, { x: 0, y: 0 }, { x: 0, y: 0 }, b);
  }

  assert.ok(cases.length >= 40, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/placesRust.test.ts after a wanted change");
});
