// Gamepad section: its HTML and the live display (status line, speed, axis bars) now come from Rust
// (src-wasm/gamepadui.rs, commands gp_panel and gp_view). Display only – whether the machine may move (deadman, block
// reasons) is still decided by gamepad.ts / jogrules.rs. Must give exactly what the former TypeScript versions gave
// (pinned in fixtures/gppanel- and gpview-pinned.json.gz): all seven languages, every status, speed levels, odd feeds, axes beyond ±1, NaN/Infinity axes, -0.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { gamepadPanelHtmlWith, gpView, type GpViewIn } from "../src/ui/gamepadUi.ts";
import { pinned } from "./pinned.ts";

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
  // the texts per language and the HTML pinned together (fixtures/gppanel-pinned.json.gz)
  const P = pinned<{ keys: string[]; cases: { tx: Record<string, string>; html: string }[] }>("gppanel");
  for (const { tx, html } of P.cases) {
    assert.equal(rustNow<{ html: string }>("gp_panel", { tx })?.html, html);
    assert.equal(gamepadPanelHtmlWith(k => tx[k] ?? k), html);
  }
  assert.deepEqual([...new Set(keys)].sort(), P.keys, "Rust still asks for the same texts");
});

test("gamepad live display from Rust equals the window's", () => {
  const AX = [0, -0, 0.5, -0.5, 1, -1, 1.5, -7, 0.123456789, -0.3333333333, 1e-9, -1e-9, 5e-324, NaN, Infinity, -Infinity, 0.1, 0.7];
  const REASONS = [null, "", "notConnected", "protocol", "alarm", "job", "busy", "dialog", "focus", "state"];
  const P = pinned<{ j: GpViewIn; want: unknown }[]>("gpview");
  for (const { j, want } of P) {
    assert.deepEqual(rustNow("gp_view", j), want, JSON.stringify(j));
    assert.deepEqual(gpView(j), want);
  }
  assert.equal(P.length, 6000);
  // odd level or feed: cleaned before asking Rust (feed 0, level 1), the display stays usable
  const odd: GpViewIn = { v: { api: true, pad: null, reason: null, driving: false, level: 7 }, enabled: true, deadman: 4, maxFeed: NaN, maxFeedZ: 1 };
  const o = gpView(odd);
  assert.equal(o.key, "gp.st.noPad");
  assert.ok(Number.isFinite(o.speed.f) && Number.isFinite(o.speed.p));
});
