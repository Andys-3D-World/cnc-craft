// Word tile ornaments are calculated only in Rust (src-tauri/src/wordtiles.rs, here the WebAssembly build): the words,
// the crossword layout (best of 40 tries or one try with a seed), the plates and the tiles. The answers were pinned in
// tests/fixtures/wordtiles-cases.json.gz while TypeScript did it too and both were the same; Rust must still give them.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test word_tiles
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { WordTileOptions } from "../src/wordTiles.ts";
import { near, parseWords, rust } from "./rustGen.ts";

const file = new URL("./fixtures/wordtiles-cases.json.gz", import.meta.url);
type Opts = WordTileOptions & { words: string };
/** what the word tiles window (src-ui/wt.rs) gets from Rust */
const run = (o: Opts, seed: number) => rust("word_tiles_check", { job: { o, seed } });
const base: Opts = { shape: "round", d: 90, frame: 4, footer: 30, holeD: 4, words: "ANNA\nPAUL\nLENA\nMAX" };

test("word tiles: pinned result for Rust (wordtiles-cases.json.gz)", () => {
  const cases: unknown[] = [];
  for (const text of ["anna, paul;lena\nmax", "Jörg <3 Müller", "straße\n\n,,a,bb,CC", "x1\ny2\nz3\n" + "abcdefghijklmn\n".repeat(14), "ÄÖÜ äöü 123"]) cases.push({ name: `words ${text.slice(0, 12)}`, text, words: parseWords(text) });
  const add = (name: string, more: Partial<Opts>, seed = 0) => { const o = { ...base, ...more }; cases.push({ name, job: { o, seed }, want: JSON.parse(JSON.stringify(run(o, seed))) }); };
  add("family round", {});
  add("family square", { shape: "rect" });
  for (const seed of [1, 7, 12345]) add(`seed ${seed}`, {}, seed);
  add("long names", { words: "MAXIMILIAN\nCHRISTINE\nANTON\nINES\nTIM", d: 120 });
  add("no common letter", { words: "ABC\nXYZ\nDEF" });
  add("one word", { words: "OMA" });
  add("hearts", { words: "MAMA <3\nPAPA\n<3<3" });
  add("small plate", { d: 40, frame: 2, footer: 40, holeD: 3 });
  add("big plate", { d: 200, frame: 10, footer: 15, holeD: 8, shape: "rect" });
  add("empty", { words: "" });
  add("many words", { words: "OTTO\nTOM\nMIA\nAMY\nYVO\nOLE\nELLA\nLEA\nAL\nLARS\nSARA\nANA", d: 150 });
  add("digits", { words: "2024\n2025\n42", shape: "rect" });
  add("narrow footer", { footer: 12, frame: 1 });
  assert.ok(cases.length >= 20);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
