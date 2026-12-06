// Tool change window: which buttons and hints belong to which step is now decided in Rust (src-wasm/tcfloat.rs, command
// tc_float). At the machine this window holds the Stop button during a tool change, so it must give exactly what
// tcFloatHtmlTs in src/ui/toolChangeHtml.ts gives: every step (and an unknown one), tool change and warm-up re-measure,
// GRBL or not, with and without a measured length, plate zero, spindle and message, and texts with & < > " and emoji.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { tcFloatHtml, tcFloatHtmlTs, type TcTexts, type TcView } from "../src/ui/toolChangeHtml.ts";

const STATES = ["manual", "parking", "measureRef", "travel", "waitSwap", "waitPlate", "probing", "failed", "waitRemove",
  "atc", "atcStep", "returning", "waitResume", "aborted", "idle", "", "x"];
const KEYS: (keyof TcTexts)[] = ["title", "tool", "step", "resDelta", "resPlate", "resSpindle", "stepText", "stepHint", "stop",
  "plateNow", "resume", "measure", "skip", "probe", "retry", "removed", "magStep", "close"];
const ODD = ["", "Werkzeugwechsel", "a & b", "<i>x</i>", "\"q\"", "it's", "😀 Ünï", "6.35 mm", "\n", "${x}", "&amp;"];

let seed = 5;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];

test("tool change window from Rust equals the window's", () => {
  let n = 0;
  for (const st of STATES) {
    for (let i = 0; i < 64; i++) {
      const tx = {} as TcTexts;
      for (const k of KEYS) tx[k] = i === 0 ? k : pick(ODD) + pick(ODD);
      const v: TcView = { st, drift: !!(i & 1), grbl: !!(i & 2), delta: !!(i & 4), zSet: !!(i & 8), spindle: !!(i & 16),
        msg: i & 32 ? pick(ODD) : "", tx };
      const want = tcFloatHtmlTs(v);
      const r = rustNow<{ html: string }>("tc_float", v);
      assert.ok(r, "Rust answers");
      assert.equal(r.html, want, JSON.stringify(v));
      assert.equal(tcFloatHtml(v), want);
      // Stop is there in every step but "aborted"
      assert.equal(want.includes('id="tc-b-stop"'), st !== "aborted");
      n++;
    }
  }
  assert.equal(n, STATES.length * 64);
});
