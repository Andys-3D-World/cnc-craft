// Gamepad section: its HTML and the live display (status line, speed, axis bars) now come from Rust
// (src-wasm/gamepadui.rs, commands gp_panel and gp_view). Display only – whether the machine may move (deadman, block
// reasons) is still decided by gamepad.ts / jogrules.rs. Must give exactly what the *Ts versions in src/ui/gamepadUi.ts
// give: all seven languages, every status, speed levels, odd feeds, axes beyond ±1, NaN/Infinity axes, -0.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { gamepadPanelHtmlTs, gamepadPanelHtmlWith, gpView, gpViewTs, type GpViewIn } from "../src/ui/gamepadUi.ts";

let seed = 9;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];

test("gamepad section HTML from Rust equals the window's", () => {
  const dir = new URL("../src/i18n/lang/", import.meta.url);
  const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
  const keys = rustNow<{ keys: string[] }>("gp_panel", { keys: true })?.keys;
  assert.ok(keys && keys.length > 15);
  const trs: ((k: string) => string)[] = langs.map(d => (k: string) => d[k] ?? k);
  trs.push(k => k);
  for (let i = 0; i < 20; i++) { const m = new Map<string, string>(); trs.push(k => { if (!m.has(k)) m.set(k, pick(["&", "<b>", "\"x\"", "it's", "😀", k, ""]) + pick(["", "a", "<"])); return m.get(k)!; }); }
  for (const tr of trs) {
    const want = gamepadPanelHtmlTs(tr);
    const tx: Record<string, string> = {};
    for (const k of keys) tx[k] = tr(k);
    assert.equal(rustNow<{ html: string }>("gp_panel", { tx })?.html, want);
    assert.equal(gamepadPanelHtmlWith(tr), want);
  }
  const used = new Set<string>();
  gamepadPanelHtmlTs(k => { used.add(k); return k; });
  assert.deepEqual([...used].sort(), [...new Set(keys)].sort());
});

test("gamepad live display from Rust equals the window's", () => {
  const AX = [0, -0, 0.5, -0.5, 1, -1, 1.5, -7, 0.123456789, -0.3333333333, 1e-9, -1e-9, 5e-324, NaN, Infinity, -Infinity, 0.1, 0.7];
  const REASONS = [null, "", "notConnected", "protocol", "alarm", "job", "busy", "dialog", "focus", "state"];
  let n = 0;
  for (let i = 0; i < 6000; i++) {
    const pad = rnd() < 0.2 ? null : { standard: rnd() < 0.7, axes: Array.from({ length: Math.floor(rnd() * 6) }, () => pick(AX)) };
    const v = rnd() < 0.1 ? null : { api: rnd() < 0.9, pad, reason: pick(REASONS), driving: rnd() < 0.5, level: pick([0, 1, 2, 3]) };
    const inp: GpViewIn = { v, enabled: rnd() < 0.8, deadman: pick([0, 4, 16, 17, 19, -1, 2.5]), maxFeed: pick([2000, 10, 12345.5, 0, 7]),
      maxFeedZ: pick([500, 10, 333.3, 0.4, 1]) };
    // the window gives Rust the values as JSON (NaN and Infinity become null there) – compare what both really get
    const j = JSON.parse(JSON.stringify(inp)) as GpViewIn;
    const want = gpViewTs(j);
    assert.deepEqual(rustNow("gp_view", j), want, JSON.stringify(j));
    assert.deepEqual(gpView(j), want);
    // the axes as the window has them (NaN/Infinity, -0) end up the same on screen
    assert.deepEqual(gpView(inp).axes, gpViewTs(inp).axes);
    n++;
  }
  assert.equal(n, 6000);
  // odd level or feed: the window's own way, without asking Rust
  const odd: GpViewIn = { v: { api: true, pad: null, reason: null, driving: false, level: 7 }, enabled: true, deadman: 4, maxFeed: NaN, maxFeedZ: 1 };
  assert.deepEqual(gpView(odd), gpViewTs(odd));
});
