// Milling programs around finished toolpaths (photo V-carve, mouldings): the frame – heading, tool, G21/G90/G17,
// safe height, spindle on and wait, spindle off, park, end – now comes from Rust (src-wasm/facing.rs, command
// gc_wrap). It must be the same text as wrapProgramTs in src/gcWrap.ts: comment texts of all seven languages, heading
// values in their order (also ones that contain another placeholder), odd tool names, diameters and speeds that
// round, M3 and M4, empty and long toolpaths.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { wrapProgram, wrapProgramTs, WRAP_TEXTS, type WrapJob } from "../src/gcWrap.ts";

const dir = new URL("../src/i18n/lang/", import.meta.url);
const plain = (s: string) => s.replace(/ß/g, "ss").replace(/ł/g, "l").normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^\x20-\x7E]/g, "?").replace(/[()]/g, "");
const LANGS = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);

let seed = 21;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];

test("program frame from Rust equals the window's", () => {
  let n = 0;
  for (const L of LANGS) for (const key of ["pvc.gcHead", "deco.gcMould", "face.gcHead", "no.such.key"]) for (let k = 0; k < 120; k++) {
    const texts = Object.fromEntries([key, ...WRAP_TEXTS].filter(x => L[x] !== undefined).map(x => [x, plain(L[x])]));
    const vals: [string, string | number][] = [["w", pick([100, 0.1 + 0.2, 1e21, 25.4, -0])], ["h", pick([50, 1 / 3, 7])], ["s", pick([0.5, "{w}", 2])]];
    const j: WrapJob = {
      texts, head: { key, vals: vals.slice(0, 1 + Math.floor(rnd() * 3)) }, name: pick(["V-Bit 60", "{d}", "Fraeser 6mm", "", "a,b: c"]),
      d: pick([6, 6.35, 3.175, 0.05, 0.25, 12.45, 1e-7]), rpm: pick([12000, 18000.5, 9999.4, 0, 24000.49]), spindle: pick(["M3", "M4"]),
      lines: Array.from({ length: Math.floor(rnd() * 40) }, (_, i) => `G1 X${i} Y${(i * 0.37).toFixed(3)} F800`)
    };
    const want = wrapProgramTs(j);
    assert.equal(wrapProgram(j), want, JSON.stringify(j).slice(0, 400));
    n++;
  }
  assert.ok(n >= 3000);
});
