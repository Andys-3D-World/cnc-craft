// Right panel skeleton: the job bar (Start/Pause/Stop), the three tabs and the console now come from Rust
// (src-wasm/rightpanel.rs, command right_panel). The buttons are bound by id afterwards, so the HTML must be exactly what
// rightPanelHtmlTs in src/ui/rightPanelHtml.ts gives: all seven languages, missing keys, texts with & < > " ' and emoji,
// and odd part strings (they are put in as they are).
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { RP_SLOTS, rightPanelHtml, rightPanelHtmlTs, type RpSlots } from "../src/ui/rightPanelHtml.ts";

const dir = new URL("../src/i18n/lang/", import.meta.url);
const LANGS = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);

let seed = 11;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];
const ODD = ["", "&", "<b>x</b>", "\"quoted\"", "it's", "a & b < c > d", "😀 Ünïcödé", "${x}", "{T:rp.stop}", "{s:vfdPanel}", "\n\t", "&amp;"];

function slots(odd: boolean): RpSlots {
  const s = {} as RpSlots;
  for (const n of RP_SLOTS) s[n] = odd ? pick(ODD) + pick(ODD) : `<div id="slot-${n}">${n}</div>`;
  return s;
}

test("right panel skeleton from Rust equals the window's", () => {
  const keys = rustNow<{ keys: string[] }>("right_panel", { keys: true })?.keys;
  assert.ok(keys && keys.length > 150, "Rust names its keys");
  assert.ok(keys.includes("rp.stop") && keys.includes("rp.stopTip") && keys.includes("rp.cmdPh"));
  const cases: { tr: (k: string) => string; odd: boolean }[] = [];
  for (const d of LANGS) cases.push({ tr: k => d[k] ?? k, odd: false });
  cases.push({ tr: k => k, odd: false });
  for (let i = 0; i < 40; i++) {
    const m = new Map<string, string>();
    cases.push({ tr: k => { if (!m.has(k)) m.set(k, rnd() < 0.2 ? k : pick(ODD) + pick(ODD)); return m.get(k)!; }, odd: rnd() < 0.5 });
  }
  for (const c of cases) {
    const s = slots(c.odd);
    const want = rightPanelHtmlTs(c.tr, s);
    const tx: Record<string, string> = {};
    for (const k of keys) tx[k] = c.tr(k);
    const r = rustNow<{ html: string }>("right_panel", { tx, s });
    assert.ok(r, "Rust answers");
    assert.equal(r.html, want);
    assert.equal(rightPanelHtml(c.tr, s), want);
  }
  // every key the window uses is one Rust asks for (else Rust would show the bare key)
  const used = new Set<string>();
  rightPanelHtmlTs(k => { used.add(k); return k; }, slots(false));
  assert.deepEqual([...used].sort(), [...new Set(keys)].sort());
  // a missing part is an error, not an empty hole – then the window's own skeleton is used
  const s = slots(false) as Partial<RpSlots>;
  delete s.vfdPanel;
  assert.equal(rustNow("right_panel", { tx: {}, s }), null);
});
