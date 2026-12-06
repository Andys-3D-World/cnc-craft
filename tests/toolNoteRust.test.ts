// Tool change: whether a pause comment is a tool change (and which tool) is now decided in Rust
// (src-wasm/toolnote.rs, command tool_note). At the machine this decides whether M0 starts the tool change, so it
// must give exactly what the former TypeScript calculation gave (pinned in fixtures/toolnote-pinned.json.gz): the comment in all seven built-in languages,
// upper/lower case mixed, names with commas, colons and digits, diameters like 6, 6.35, 1.2.3, "." or a huge
// number, extra or missing text, line breaks, non-ASCII letters, and odd templates (regex characters, a missing key).
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { parseToolNoteWith, type ToolNote } from "../src/toolNote.ts";
import { pinned } from "./pinned.ts";

test("tool change comments from Rust equal the window's", () => {
  const notes = ["", "Pause", "TOOL CHANGE 2: insert V-Bit, diameter 6.35 mm, re-zero Z",
    // long s and Kelvin sign: upper case is S / K, but /i without u never matches them to ASCII
    "TOOL CHANGE 2: in\u017fert V, diameter 6 mm, re-zero Z", "WER\u212aZEUGWECHSEL 1: x, Durchmesser 3 mm einsetzen, Z neu nullen"];
  // inputs and answers pinned together, so a later change of a language text does not change the cases
  type Case = { n: string; set: 0 | 1 | 2; want: ToolNote };
  const P = pinned<{ tpls: string[]; odd: string[]; cases: Case[] }>("toolnote");
  const sets = [P.tpls, P.odd, [...P.odd, ...P.tpls]];
  let found = 0;
  for (const { n, set, want } of P.cases) {
    const tpls = sets[set];
    const r = rustNow<{ r: ToolNote }>("tool_note", { note: n, tpls });
    assert.ok(r, "Rust answers");
    assert.deepEqual(r.r, want, JSON.stringify({ n, set }));
    assert.deepEqual(parseToolNoteWith(n, tpls), want);
    if (want && set === 0) found++;
  }
  assert.ok(found > 2000, "enough notes are tool changes: " + found);
  assert.equal(parseToolNoteWith(notes[3], P.tpls), null);
  assert.equal(parseToolNoteWith(notes[4], P.tpls), null);
});
