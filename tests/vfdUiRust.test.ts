// VFD window (frequency converter over Modbus): the section's HTML, reading register fields ("0x2000", "2000h", 8192),
// the error texts, the speed/fault display and the number fields now come from Rust (src-wasm/vfdui.rs, commands
// vfd_panel and vfd_ui). They must give exactly what the *Ts versions in src/ui/vfdUi.ts give – JavaScript's Number(),
// parseInt(…, 16), Math.round/min/max and toFixed included, also for nonsense input, -0, huge numbers and odd spaces.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import {
  vfdPanelHtmlTs, vfdPanelHtmlWith, vfdRegTs, vfdErrTs, vfdStatusViewTs, vfdFieldTs, vfdSetRpmTs, VFD_FIELDS,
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

const SP = [" ", "\t", "\n", " ", "﻿", " ", "\u0085", "　", "᠎", ""];
const BITS = ["0", "1", "9", "12", "2000", "8192", "65535", "65536", "0x", "0X", "x", "h", "H", "-", "+", ".", "e", "E", "e+3",
  "e-1", "Infinity", "infinity", "NaN", "0b", "0B", "0o", "0O", "7", "f", "F", "g", "z", "_", "1_0", "00", "ff", "FFFF", "10000",
  "İ", "K", "ß", "😀", ",", "5.", ".5", "1e400", "1e-400", "1".repeat(30), "f".repeat(20), "f".repeat(300), "1".repeat(1100), "-0"];
function word(): string {
  let s = "";
  const n = 1 + Math.floor(rnd() * 4);
  for (let i = 0; i < n; i++) s += pick(BITS);
  return pick(SP) + s + pick(SP);
}
const FIXED = ["", " ", "0x2000", "2000h", "0x 12", "0x0x12", "0x-12", "-0", "0x-0", "-0h", "+5", "+0x1", "0x12zz", "12zz", "1.e2",
  ".5e1", "0b101", "0o17", "0B101", "1e3", "65535.0000000000001", "0.1e1", "Infinity", "-Infinity", "1e", "1e+", ".", "..",
  "0x" + "f".repeat(256), "0x" + "f".repeat(255) + "e", "0x1" + "0".repeat(256), "0b" + "1".repeat(1100), "  ﻿8192 "];

test("VFD panel HTML from Rust equals the window's", () => {
  const dir = new URL("../src/i18n/lang/", import.meta.url);
  const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
  const keys = rustNow<{ keys: string[] }>("vfd_panel", { keys: true })?.keys;
  assert.ok(keys && keys.length > 40);
  const trs: ((k: string) => string)[] = langs.map(d => (k: string) => d[k] ?? k);
  trs.push(k => k);
  for (let i = 0; i < 30; i++) { const m = new Map<string, string>(); trs.push(k => { if (!m.has(k)) m.set(k, pick(["&", "<b>", "\"x\"", "it's", "😀", "a'b\"c", k, ""]) + pick(BITS)); return m.get(k)!; }); }
  for (const tr of trs) {
    const want = vfdPanelHtmlTs(tr);
    const tx: Record<string, string> = {};
    for (const k of keys) tx[k] = tr(k);
    assert.equal(rustNow<{ html: string }>("vfd_panel", { tx })?.html, want);
    assert.equal(vfdPanelHtmlWith(tr), want);
  }
  const used = new Set<string>();
  vfdPanelHtmlTs(k => { used.add(k); return k; });
  assert.deepEqual([...used].sort(), [...new Set(keys)].sort());
});

test("VFD register fields, number fields and set speed from Rust equal the window's", () => {
  const inputs = [...FIXED];
  for (let i = 0; i < 6000; i++) inputs.push(word());
  let valid = 0;
  for (const v of inputs) {
    const want = vfdRegTs(v);
    same(rustNow<{ n: number | null }>("vfd_ui", { op: "reg", v })?.n, want, "reg " + JSON.stringify(v));
    same(vfdReg(v), want, "reg " + JSON.stringify(v));
    if (want !== null) valid++;
    for (const id of [...Object.keys(VFD_FIELDS), "vfd-rpm"]) {
      const maxRpm = pick([24000, 1, 0, 100000, 12345.6]);
      const f = vfdFieldTs(id, v, maxRpm);
      same(rustNow<{ v: number }>("vfd_ui", { op: "field", id, v, maxRpm })?.v, f, id + " " + JSON.stringify(v));
      same(vfdField(id, v, maxRpm), f, id);
    }
    const maxRpm = pick([24000, 0, 18000.5]);
    same(rustNow<{ v: number }>("vfd_ui", { op: "setRpm", v, maxRpm })?.v, vfdSetRpmTs(v, maxRpm), "setRpm " + JSON.stringify(v));
    same(vfdSetRpm(v, maxRpm), vfdSetRpmTs(v, maxRpm), "setRpm");
  }
  assert.ok(valid > 300, "enough valid register texts: " + valid);
});

test("VFD error texts and status display from Rust equal the window's", () => {
  const ERR = ["modbus-timeout", "modbus-timeout: 500 ms", "modbus-crc", "modbus-exception: 2", "modbus-exception:", "modbus-exception:   :x",
    "modbus-exception", "modbus-frame x", "modbus-io: port gone ", "modbus-io", "modbus-io:", "vfd-unit", "vfd-range", "vfd-profile",
    "not connected", "not connected ", "Error: x", "", "😀:a:b", "modbus-iox: y"];
  for (let i = 0; i < 2000; i++) ERR.push(pick(["modbus-exception", "modbus-io", "modbus-crc", "x", ""]) + pick([":", ": ", "", "::"]) + word());
  for (const m of ERR) {
    assert.deepEqual(rustNow("vfd_ui", { op: "err", m }), vfdErrTs(m), JSON.stringify(m));
    assert.deepEqual(vfdErr(m), vfdErrTs(m));
  }
  const NUM = [null, 0, -0, 0.05, 0.0500001, 0.25, 0.35, -0.25, 1.05, 12000.5, -0.4, -0.5, -1.5, 2.5, 399.95, 1e21, 1e22, -1e21, 123456.789, 3];
  const sts: (VfdStatus | null)[] = [null];
  for (let i = 0; i < 4000; i++) sts.push({ rpm: pick(NUM), hz: pick([...NUM, rnd() * 500 - 50]), fault: pick([null, 0, -0, 3, 17, 65535]) });
  for (const s0 of sts) {
    // the status always arrives from the app as JSON, where -0 is already 0 – compare what both really get
    const st = JSON.parse(JSON.stringify(s0)) as VfdStatus | null;
    const want = vfdStatusViewTs(st);
    const r = rustNow("vfd_ui", { op: "status", st });
    assert.deepEqual(r, want, JSON.stringify(st));
    assert.deepEqual(vfdStatusView(st), want);
  }
});
