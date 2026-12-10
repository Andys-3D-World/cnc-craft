// Right panel skeleton: the job bar (Start/Pause/Stop), the three tabs and the console are only in Rust
// (src-wasm/rightpanel.rs, command right_panel). The buttons are bound by id afterwards. Checked here: it builds in all
// seven languages, texts are escaped, the parts go in as they are and the job bar's buttons are there.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { RP_SLOTS, rightPanelHtml, type RpSlots } from "../src/ui/rightPanelHtml.ts";

const dir = new URL("../src/i18n/lang/", import.meta.url);
const LANGS = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
const slots = (f: (n: string) => string) => Object.fromEntries(RP_SLOTS.map(n => [n, f(n)])) as RpSlots;

test("right panel skeleton builds in all languages with its parts and buttons", () => {
  const keys = rustNow<{ keys: string[] }>("right_panel", { keys: true })?.keys;
  assert.ok(keys && keys.length > 150, "Rust names its keys");
  assert.equal(LANGS.length, 7);
  const s = slots(n => `[${n}:<b>&"']`);
  for (const d of LANGS) {
    for (const k of keys) assert.ok(k in d, k);
    const h = rightPanelHtml(k => d[k] ?? k, s);
    for (const b of ["btn-to-machine", "btn-job-start", "btn-job-pause", "btn-job-stop", "btn-job-resume", "plt-send"]) assert.equal(h.split(`id="${b}"`).length, 2, b);
    for (const n of RP_SLOTS) assert.ok(h.includes(s[n]), n);
    // cutting plotter: Send sits in the job bar, right before Stop – and only there
    assert.match(h, /id="plt-send"[^\n]*\n\s*<button id="btn-job-stop"/);
    assert.ok(!/\{(T|t|tip|ph|s):/.test(h));
  }
});

test("right panel texts are escaped; a missing part is an error, not an empty hole", () => {
  const h = rightPanelHtml(() => `<img src=x onerror="1">`, slots(() => ""));
  // raw texts ({t:…}) sit only in option lists and headings of our own; the job bar must be escaped
  const bar = h.slice(h.indexOf('id="job-bar"'), h.indexOf('class="rp-tabs"'));
  assert.ok(!bar.includes("<img"));
  const s = slots(() => "") as Partial<RpSlots>;
  delete s.vfdPanel;
  assert.equal(rustNow("right_panel", { tx: {}, s }), null);
});
