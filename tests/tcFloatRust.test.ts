// Tool change window: which buttons and hints belong to which step is decided in Rust (src-wasm/tcfloat.rs, command
// tc_float). At the machine this window holds the Stop button during a tool change: it must be there in every step (also
// an unknown one) except "aborted", whatever the other values and texts are.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { tcFloatHtml, type TcTexts, type TcView } from "../src/ui/toolChangeHtml.ts";

const STATES = ["manual", "parking", "measureRef", "travel", "waitSwap", "waitPlate", "probing", "failed", "waitRemove",
  "atc", "atcStep", "returning", "waitResume", "aborted", "idle", "", "x"];
const KEYS: (keyof TcTexts)[] = ["title", "tool", "step", "resDelta", "resPlate", "resSpindle", "stepText", "stepHint", "stop",
  "plateNow", "resume", "measure", "skip", "probe", "retry", "removed", "magStep", "close"];
const ODD = ["", "Werkzeugwechsel", "a & b", "<i>x</i>", "\"q\"", "it's", "😀 Ünï", "6.35 mm", "\n", "${x}", "&amp;"];

let seed = 5;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];

const GO: Record<string, string[]> = {
  manual: ["mresume"], waitSwap: ["go", "skip"], waitPlate: ["go", "skip"], failed: ["go", "skip"], waitRemove: ["go"],
  waitResume: ["go"], atcStep: ["go"],
};

test("tool change window: the right buttons, and Stop in every step but aborted", () => {
  let n = 0;
  for (const st of STATES) {
    for (let i = 0; i < 64; i++) {
      const tx = {} as TcTexts;
      for (const k of KEYS) tx[k] = i === 0 ? k : pick(ODD) + pick(ODD);
      const v: TcView = { st, drift: !!(i & 1), grbl: !!(i & 2), delta: !!(i & 4), zSet: !!(i & 8), spindle: !!(i & 16),
        msg: i & 32 ? pick(ODD) : "", tx };
      const r = rustNow<{ html: string }>("tc_float", v);
      assert.ok(r, "Rust answers");
      assert.equal(tcFloatHtml(v), r.html, "the window takes Rust's version");
      const ids = [...r.html.matchAll(/id="tc-b-(\w+)"/g)].map(m => m[1]);
      const want = st === "aborted" ? ["close"] : [...(st === "manual" && v.grbl ? ["plate"] : []), ...(GO[st] ?? []), "stop"];
      assert.deepEqual(ids, want, st);
      assert.ok(!r.html.includes("<i>x</i></h3>"), "title escaped");
      n++;
    }
  }
  assert.equal(n, STATES.length * 64);
});
