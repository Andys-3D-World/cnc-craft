// Simulation: which cutter each section of the program uses (read from the comments) now comes from Rust
// (src-wasm/carvetools.rs, command carve_tools). It must give exactly what the former TypeScript calculation gave
// (pinned in fixtures/carvetools-pinned.json.gz): random programs with tool changes and stops (M0, M1, M6, also look-alikes like M016), comments in brackets
// and after a semicolon, library names (longest first), "D=" in many spellings, the own tool comments in all seven
// built-in languages with numbers that need backtracking (12.5.3, 007, 0), cutter types, non-ASCII text and line
// separators.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNowBin } from "../src/wasm/rustNow.ts";
import { carveHits, type CarveHit } from "../src/sim/carveToolsCalc.ts";
import { pinned } from "./pinned.ts";

// the comment templates as the simulation gets them (ASCII, lower case) – a simple stand-in for ascii() in i18n.ts
const dir = new URL("../src/i18n/lang/", import.meta.url);
const plain = (s: string) => s.replace(/ß/g, "ss").replace(/ł/g, "l").normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^\x20-\x7E]/g, "?").replace(/[()]/g, "").toLowerCase();
const TPLS = ["gc.tool", "gc.toolChange"].flatMap(k => readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8"))[k] as string)).map(plain);

let seed = 5;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];

const NAMES = ["flat 6mm endmill", "6mm", "ball 3", "v-bit 60deg", "o-flute 4", "spiral"].sort((a, b) => b.length - a.length);
const NUMS = ["6", "6.35", "3.175", "12.5.3", "007", "0", "0.0", "1.", ".5", "100000000000000000000001"];
const WORDS = ["Ball", "V-Bit", "vbit", "Chamfer", "Engraving", "spot drill", "DRILL", "Endmill", "Ä", "😀", " ", " ", " "];

function comment(): string {
  const r = rnd();
  if (r < 0.25) return pick(TPLS).replace(/\{d\}/g, () => pick(NUMS)).replace(/\{\w+\}/g, () => pick([...WORDS, ...NAMES, "", "x, y"]));
  if (r < 0.45) return pick(["D=", "d = ", "D\t= ", "xd=", "TD=", "_d=", "d==", "D ="]) + pick(NUMS) + " " + pick(WORDS);
  if (r < 0.6) return pick(NAMES).toUpperCase() + " " + pick(WORDS);
  return Array.from({ length: Math.floor(rnd() * 5) }, () => pick([...WORDS, ...NUMS, "diameter", "mm", ",", ":"])).join(" ");
}

function line(): string {
  const r = rnd();
  const code = pick(["G1 X1 Y2", "G0 Z5", " m6 T2", "M06", "M0", "m01", "M016", "M6T3", "M1x", "  M00", "(M6) G1", "", "T4 M6", "M3 S1000", "﻿M6"]);
  if (r < 0.35) return code + " (" + comment() + ")" + (rnd() < 0.1 ? " ; " + comment() : "");
  if (r < 0.6) return code + " ;" + comment() + (rnd() < 0.1 ? "\r" : "");
  if (r < 0.65) return "(" + comment(); // never closed
  return code;
}

test("cutter per section from Rust equals the window's", () => {
  const progs: string[][] = [[], [""], ["M6"], ["(flat 6mm endmill)", "M6 (TOOL CHANGE 2: insert x, diameter 3 mm, re-zero Z)", "G1 X1"]];
  for (let k = 0; k < 1500; k++) progs.push(Array.from({ length: 1 + Math.floor(rnd() * 25) }, line));
  // programs, the templates and the answers pinned together, so a later change of a language text changes nothing here
  type C = { lines: string[]; lib: boolean; want: CarveHit[] };
  const P = pinned<{ tpls: string[]; cases: C[] }>("carvetools");
  let found = 0;
  for (const { lines, lib, want } of P.cases) {
    const names = lib ? NAMES : [];
    const h = new TextEncoder().encode(JSON.stringify({ n: lines.length, names, tpls: P.tpls }));
    const body = new TextEncoder().encode(lines.join("\n"));
    const buf = new Uint8Array(4 + h.length + body.length);
    new DataView(buf.buffer).setUint32(0, h.length, true);
    buf.set(h, 4); buf.set(body, 4 + h.length);
    const r = rustNowBin("carve_tools", buf);
    assert.ok(r, "Rust answers");
    assert.deepEqual(r.head, want, JSON.stringify(lines));
    assert.deepEqual(carveHits(lines, names, P.tpls), want);
    found += want.filter(Boolean).length;
  }
  assert.ok(found > 1000, "the cases find cutters often enough: " + found);
});
