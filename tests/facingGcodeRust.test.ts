// Facing (Planfräsen): the whole program for one side – heading, tool, G21/G90/G17, safe height, spindle on and wait,
// the toolpath, spindle off, park, end – comes from Rust (src-wasm/facing.rs, command facing_gcode). Before the old
// TypeScript copy (facingGcodeTs) was removed, Rust gave the same text in 112 programs in all seven languages; the
// answers are pinned here (fixtures/faceprog-pinned.json.gz) so a later change can't slip through unnoticed.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { pinned } from "./pinned.ts";

const KEYS = ["face.gcHead", "gc.tool", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.spindleOn", "gc.spinUp", "gc.spindleOff", "gc.park", "gc.end"];
const dir = new URL("../src/i18n/lang/", import.meta.url);
const plain = (s: string) => s.replace(/ß/g, "ss").replace(/ł/g, "l").normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^\x20-\x7E]/g, "?").replace(/[()]/g, "");

type Case = { a: Record<string, unknown>; g: string | null };

test("facing program from Rust: pinned answers", () => {
  const P = pinned<Case[]>("faceprog", () => {
    const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
    const base = { x0: 0, y0: 0, w: 100, h: 50, depth: 1, stepZ: 0.5, toolD: 20, stepOver: 0.5, feed: 1000, plunge: 200, safeZ: 5, dir: "x" };
    const vary = [{}, { dir: "y" }, { x0: 12.3456, y0: -7.77, w: 333.3, h: 123.45, depth: 0.7, stepZ: 0.3, toolD: 31.75, stepOver: 0.66, feed: 1234.5, plunge: 99.5 },
      { depth: 0 }, { bounds: { x0: 0, y0: 0, x1: 100, y1: 50 } }, { h: 0.5 }, { depth: 3, stepZ: 1 }, { stepOver: 2 }];
    const tools: [string, number][] = [["Planfraeser 30", 30], ["a,b: c {d}", 6.35], ["", 0.05]];
    const out: Case[] = [];
    let k = 0;
    for (const L of langs) for (const v of vary) for (const sp of ["M3", "M4"]) {
      const [name, d] = tools[k % tools.length];
      const a = { p: { ...base, ...v }, texts: Object.fromEntries(KEYS.map(x => [x, plain(L[x] ?? x)])), name, d, rpm: [18000, 9999.5, 0][k % 3], spindle: sp };
      k++;
      out.push({ a, g: rustNow<{ g: string | null }>("facing_gcode", a)!.g });
    }
    return out;
  });
  assert.ok(P.length >= 100);
  for (const { a, g } of P) assert.equal(rustNow<{ g: string | null }>("facing_gcode", a)!.g, g, JSON.stringify(a).slice(0, 300));
  assert.ok(P.some(c => c.g === null) && P.some(c => c.g && c.g.includes("M30")));
});
