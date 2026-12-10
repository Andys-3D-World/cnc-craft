// VFD window (frequency converter over Modbus): the section's HTML, reading register fields ("0x2000", "2000h", 8192),
// the error texts, the speed/fault display and the number fields now come from Rust (src-wasm/vfdui.rs, commands
// vfd_panel and vfd_ui). The small decisions must give what the
// former TypeScript gave (pinned in fixtures/vfdnum- and vfdstatus-pinned.json.gz) – JavaScript's Number(),
// parseInt(…, 16), Math.round/min/max and toFixed included, also for nonsense input, -0, huge numbers and odd spaces.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { pinned } from "./pinned.ts";
import {
  vfdPanelHtml,
  vfdReg, vfdErr, vfdStatusView, vfdField, vfdSetRpm, type VfdStatus,
} from "../src/ui/vfdUi.ts";

let seed = 21;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];
// JSON keeps -0 apart from 0 only as text: compare the way the window stores it, plus Object.is for -0 itself
const same = (a: unknown, b: unknown, why: string) => {
  assert.equal(JSON.stringify(a), JSON.stringify(b), why);
  if (typeof a === "number") assert.ok(Object.is(a, b), why + " (-0)");
};

const BITS = ["0", "1", "9", "12", "2000", "8192", "65535", "65536", "0x", "0X", "x", "h", "H", "-", "+", ".", "e", "E", "e+3",
  "e-1", "Infinity", "infinity", "NaN", "0b", "0B", "0o", "0O", "7", "f", "F", "g", "z", "_", "1_0", "00", "ff", "FFFF", "10000",
  "İ", "K", "ß", "😀", ",", "5.", ".5", "1e400", "1e-400", "1".repeat(30), "f".repeat(20), "f".repeat(300), "1".repeat(1100), "-0"];

test("VFD panel builds in all languages, escapes its texts and has its Stop button", () => {
  const dir = new URL("../src/i18n/lang/", import.meta.url);
  const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
  assert.equal(langs.length, 7);
  const keys = rustNow<{ keys: string[] }>("vfd_panel", { keys: true })?.keys;
  assert.ok(keys && keys.length > 20);
  for (const d of langs) {
    for (const k of keys) assert.ok(k in d, k);
    const h = vfdPanelHtml(k => d[k] ?? k);
    assert.ok(h.includes('id="vfd-stop"') && h.includes('id="vfd-connect"'));
    assert.ok(!/\{(T|t|tip|ph|s|h|a|e):/.test(h));
  }
  assert.ok(!vfdPanelHtml(() => "<img src=x>").includes("<img"));
});

interface NumPin { v: string; reg: number | null; f: { id: string; maxRpm: number; v: unknown }[]; setMax: number; set: unknown }

test("VFD register fields, number fields and set speed from Rust equal the former window's", () => {
  const pins = pinned<NumPin[]>("vfdnum");
  assert.ok(pins.length > 6000);
  let valid = 0;
  for (const p of pins) {
    const v = p.v;
    same(rustNow<{ n: number | null }>("vfd_ui", { op: "reg", v })?.n, p.reg, "reg " + JSON.stringify(v));
    same(vfdReg(v), p.reg, "reg " + JSON.stringify(v));
    if (p.reg !== null) valid++;
    for (const { id, maxRpm, v: f } of p.f) {
            same(rustNow<{ v: number }>("vfd_ui", { op: "field", id, v, maxRpm })?.v, f, id + " " + JSON.stringify(v));
      same(vfdField(id, v, maxRpm), f, id);
    }
    const want = p.set;
    same(rustNow<{ v: number }>("vfd_ui", { op: "setRpm", v, maxRpm: p.setMax })?.v, want, "setRpm " + JSON.stringify(v));
    same(vfdSetRpm(v, p.setMax), want, "setRpm");
  }
  assert.ok(valid > 300, "enough valid register texts: " + valid);
});

interface StPin { err: { m: string; want: unknown }[]; st: { st: VfdStatus | null; want: unknown }[] }

test("VFD error texts and status display from Rust equal the former window's", () => {
  const p = pinned<StPin>("vfdstatus");
  assert.ok(p.err.length > 2000 && p.st.length > 4000);
  for (const { m, want } of p.err) {
    assert.deepEqual(rustNow("vfd_ui", { op: "err", m }), want, JSON.stringify(m));
    assert.deepEqual(vfdErr(m), want);
  }
  for (const { st, want } of p.st) {
    assert.deepEqual(rustNow("vfd_ui", { op: "status", st }), want, JSON.stringify(st));
    assert.deepEqual(vfdStatusView(st), want);
  }
});

test("nonsense input never sets a speed or guesses a register", () => {
  assert.equal(vfdSetRpm("abc", 24000), 0);
  assert.equal(vfdField("vfd-rpm", "x", 24000), 0);
  assert.equal(vfdReg("zz"), null);
});
