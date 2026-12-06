// Tool change: whether a pause comment is a tool change (and which tool) is now decided in Rust
// (src-wasm/toolnote.rs, command tool_note). At the machine this decides whether M0 starts the tool change, so it
// must give exactly what parseToolNoteTs in src/toolNote.ts gives: the comment in all seven built-in languages,
// upper/lower case mixed, names with commas, colons and digits, diameters like 6, 6.35, 1.2.3, "." or a huge
// number, extra or missing text, line breaks, non-ASCII letters, and odd templates (regex characters, a missing key).
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { parseToolNoteTs, parseToolNoteWith, type ToolNote } from "../src/toolNote.ts";

// the templates as toolChange.ts gets them – a simple stand-in for ascii() in i18n.ts
const dir = new URL("../src/i18n/lang/", import.meta.url);
const plain = (s: string) => s.replace(/ß/g, "ss").replace(/ł/g, "l").normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^\x20-\x7E]/g, "?").replace(/[()]/g, "");
const TPLS = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => plain(JSON.parse(readFileSync(new URL(f, dir), "utf8"))["gc.toolChange"] as string));
const ODD = ["T{i} $^.*+?|[x]\\ {name} {d}", "{name}{d}", "x {name} y", "{i}{d}{name}{x}", "{d} {d} {name}", "", "TOOL {name}:{i}"];

let seed = 3;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];

const NAMES = ["V-Bit 60", "Flat 6mm, 2 flutes", "a", "Kugel: 3", "T1", "x, diameter 3 mm", "Ae", "😀", "é", "line\nbreak", "  ", "{name}", "5"];
const DIAS = ["6", "6.0", "6.35", "1.2.3", ".", "007", "", "1e3", "x", "99999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999"];
const NUMS = ["1", "2", "12", "", "x", "0"];

function note(): string {
  const t = pick(TPLS);
  let s = t.replace(/\{i\}/g, () => pick(NUMS)).replace(/\{name\}/g, () => pick(NAMES)).replace(/\{d\}/g, () => pick(DIAS));
  const r = rnd();
  if (r < 0.15) s = s.toUpperCase();
  else if (r < 0.3) s = s.toLowerCase();
  else if (r < 0.35) s = s + pick(["!", " ", "\n", "x"]);
  else if (r < 0.4) s = pick([" ", "x", "("]) + s;
  else if (r < 0.45) s = s.replace(/a/g, "ä");
  else if (r < 0.5) s = s.slice(0, Math.floor(rnd() * s.length));
  return s;
}

test("tool change comments from Rust equal the window's", () => {
  const notes = ["", "Pause", "TOOL CHANGE 2: insert V-Bit, diameter 6.35 mm, re-zero Z",
    // long s and Kelvin sign: upper case is S / K, but /i without u never matches them to ASCII
    "TOOL CHANGE 2: in\u017fert V, diameter 6 mm, re-zero Z", "WER\u212aZEUGWECHSEL 1: x, Durchmesser 3 mm einsetzen, Z neu nullen"];
  for (let k = 0; k < 6000; k++) notes.push(note());
  let found = 0;
  for (const n of notes) {
    for (const tpls of [TPLS, ODD, [...ODD, ...TPLS]]) {
      const want = parseToolNoteTs(n, tpls);
      const r = rustNow<{ r: ToolNote }>("tool_note", { note: n, tpls });
      assert.ok(r, "Rust answers");
      assert.deepEqual(r.r, want, JSON.stringify({ n, tpls: tpls === TPLS ? "built-in" : tpls }));
      assert.deepEqual(parseToolNoteWith(n, tpls), want);
      if (want && tpls === TPLS) found++;
    }
  }
  assert.ok(found > 2000, "enough notes are tool changes: " + found);
  assert.equal(parseToolNoteWith(notes[3], TPLS), null);
  assert.equal(parseToolNoteWith(notes[4], TPLS), null);
});
