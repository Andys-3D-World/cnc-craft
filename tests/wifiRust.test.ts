// WLAN setup: which commands go to the board (and the checks around them) now come from Rust (src-wasm/wifiplan.rs,
// command "wifi"). They must be the same as the former TypeScript calculation (pinned in fixtures/wifi*-pinned.json.gz) for every firmware, both modes, with and without
// the web interface, MKS boards, grblHAL $39/$70 values, host names and many awkward SSIDs and passwords
// (real-time characters, umlauts, brackets, spaces, %, emoji, too short/long, control characters).
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import * as W from "../src/wifiCodec.ts";
import { rustNow } from "../src/wasm/rustNow.ts";
import { pinned } from "./pinned.ts";

const ssids = ["Haus", "Haus Netz", "Wölfe-WLAN", "a(b);c", "x".repeat(32), "x".repeat(33), "   ", "net]1", "ne=t", "50%", "Café ☕", "🚀Rakete", "tab\there", "üüüüüüüüüüüüüüüüü"];
const pws = ["", "geheim12", "pa!ss?wo~rd", "Passwört1", "with space1", "(semi);col", "p=w]1abcd", "short", "y".repeat(63), "y".repeat(64), "€€€€€€€€", "100%sure", "😀😀😀😀😀😀"];

test("WLAN plan from Rust equals the window's", () => {
  type A = [W.WifiFw, W.WifiMode, string, string, boolean, string | null, boolean, string, string | null, string];
  const cases: A[] = [];
  for (const fw of ["fluidnc", "grblhal", "esp32", "none"] as W.WifiFw[]) for (const mode of ["sta", "ap"] as W.WifiMode[])
    for (const ssid of ssids) for (const pw of pws) for (const [canWeb, mks] of [[false, false], [true, false], [true, true], [false, true]])
      for (const [hal39, hal70, host] of [[null, null, ""], ["1", "6", "laser-garage"], ["0", "7", "x"], [" 12abc", "-4", "mks"], ["", "99999999999", "a"]] as [string | null, string | null, string][])
        cases.push([fw, mode, ssid, pw, canWeb, hal39, mks, host, hal70, cases.length % 2 ? "$300" : "$320"]);
  const wants = pinned<unknown[]>("wifiplan");
  for (const [i, [fw, mode, ssid, pw, canWeb, hal39, mks, host, hal70, halHostKey]] of cases.entries()) {
    const r = rustNow("wifi", { op: "plan", fw, mode, ssid, pw, canWeb, hal39, mks, host, hal70, halHostKey });
    assert.ok(r, "Rust answered");
    assert.deepEqual(r, wants[i], `${fw} ${mode} ${JSON.stringify(ssid)} ${JSON.stringify(pw)} web=${canWeb} mks=${mks} ${hal39}/${hal70}/${host}`);
    assert.deepEqual(W.planWifi(fw, mode, ssid, pw, canWeb, hal39, mks, host, hal70, halHostKey), wants[i]);
  }
  assert.equal(cases.length, 4 * 2 * ssids.length * pws.length * 4 * 5);
});

test("WLAN text helpers from Rust equal the window's", () => {
  const texts = [...ssids, ...pws, "Laser Garage", "  Fräse Nr. 2!! ", "ÆØÅ æøå", "İstanbul ΣΑΣ", "a--b__c", "-x-", "x".repeat(40) + "-y", "ﬁle ①②", "",
    "MKS_DLC32", "mks-grbl", "mksdlc3", "mks", "mks_", "mks__", "mks-x", "ESP32-ab_C9", "esp32", "GrblHAL", " fluidnc ", "esp3d", "espressif", "grblesp", "laser"];
  const FWS = ["fluidnc", "grblhal", "esp32", "none"] as W.WifiFw[];
  const wants = pinned<{ a: unknown; f: string; h: string; d: boolean; l: string[] }[]>("wifitext");
  for (const [i, s] of texts.entries()) {
    const w = wants[i];
    assert.deepEqual(rustNow("wifi", { op: "analyze", s }), w.a, `analyze ${s}`);
    assert.deepEqual(W.analyze(s), w.a);
    assert.equal(rustNow("wifi", { op: "fluidEncode", s }), w.f, `fluidEncode ${s}`);
    assert.equal(W.fluidEncode(s), w.f);
    assert.equal(rustNow("wifi", { op: "hostSlug", s }), w.h, `hostSlug ${s}`);
    assert.equal(W.hostSlug(s), w.h);
    assert.equal(rustNow("wifi", { op: "isDefaultHost", s }), w.d, `isDefaultHost ${s}`);
    assert.equal(W.isDefaultHost(s), w.d);
    FWS.forEach((fw, k) => { assert.equal(rustNow("wifi", { op: "hostLine", fw, host: s, halHostKey: "$300" }), w.l[k]); assert.equal(W.hostLine(fw, s, "$300"), w.l[k]); });
  }
});

test("WLAN scan list from Rust equals the window's", () => {
  const answers = [
    [`{"AP_LIST":[{"SSID":"Haus","SIGNAL":"80","IS_PROTECTED":"1"},{"SSID":"Nachbar","SIGNAL":"45","IS_PROTECTED":"0"}]}`],
    ["[ESP410]", `{"AP_LIST":[`, `{"SSID":"A b","SIGNAL":-61,"IS_PROTECTED":true},`, `{"SSID":"A b","SIGNAL":"90","IS_PROTECTED":false},`, `{"SSID":"","SIGNAL":"99"}]}`, "ok"],
    [`{"SSID":"W\\u00f6lfe \\"x\\"","SIGNAL":"-120"}{"SSID":"z","signal":"5","is_protected":"TRUE"}{"SSID" : "q" , "SIGNAL" : " 7"}`],
    [`{ "x": 1, "SSID":"brace{in}name","SIGNAL":"30"} {"SSID":"open"{"SSID":"inner","SIGNAL":"-0"}`],
    [`{"SSID":"bad\\escape","SIGNAL":"200"}{"SSID":"  ","SIGNAL":"1"}{"SIGNAL":"5","SSID":"later","IS_PROTECTED":"maybe","IS_PROTECTED":"0"}`],
    [`{"SSID":"x","SIGNAL":"abc","SIGNAL":"12"}{"SSID":"y","SIGNAL":"-","SIGNAL":"-3"}{"SSID":"tab\tname","SIGNAL":"\\"5"}`],
    [""], [],
  ];
  const wants = pinned<unknown[]>("wifiap");
  for (const [i, lines] of answers.entries()) {
    assert.deepEqual(W.parseApList(lines), wants[i], JSON.stringify(lines));
    assert.ok(rustNow("wifi", { op: "apList", lines }), "Rust answered");
  }
});
