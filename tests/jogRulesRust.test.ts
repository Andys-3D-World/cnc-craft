// Gamepad and hold-to-jog: TypeScript (src/gamepadLogic.ts, src/holdJogLogic.ts) and Rust (src-tauri/src/jogrules.rs) must
// clean the settings, map the buttons, turn the stick or arrow into a speed and short $J= steps inside the bed and the
// travel, and decide when to drive, stop or repeat the jog cancel the same way. Calls are [name, ...args]; the answers are
// pinned in tests/fixtures/jogrules-cases.json.gz; `cargo test same_jog_rules` runs the same calls in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/jogRulesRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import * as gp from "../src/gamepadLogic.ts";
import * as hj from "../src/holdJogLogic.ts";

const file = new URL("./fixtures/jogrules-cases.json.gz", import.meta.url);
const json = (v: unknown) => JSON.parse(JSON.stringify(v === undefined ? null : v));

test("jog rules: pinned result for Rust (jogrules-cases.json.gz)", () => {
  const cases: [unknown[], unknown][] = [];
  const fns = { ...gp, ...hj } as unknown as Record<string, (...a: any[]) => unknown>;
  const run = (name: string, ...args: unknown[]) => {
    const copy = json(args); // die Rechnung darf ihre Eingaben nicht verändern – Rust bekommt sie vorher
    cases.push([[name, ...copy], json(fns[name](...args))]);
  };

  // ---- Gamepad: Einstellungen ----
  for (const i of [0, 3, 16, 17, 19, -1, 1.5]) run("buttonLabel", i);
  run("defaultConfig");
  for (const raw of [null, undefined, 5, "x", [], [1, 2], {}, { enabled: true }, { enabled: "true", deadman: 7, deadzone: 0.3, maxFeed: 9000, maxFeedZ: 100 },
    { deadman: 25, deadzone: 0.01, maxFeed: 1e9, maxFeedZ: 1 }, { deadman: -1, deadzone: "0.2", maxFeed: "", maxFeedZ: null }, { deadman: 2.5, deadzone: true, maxFeed: [300] },
    { deadman: "3", buttons: { startPause: 4, stop: 4, home: "5", zeroXY: 5, zeroZ: 19, speedUp: 20, speedDown: -2, zUp: 6, zDown: 6 } },
    { buttons: { startPause: null, stop: "", home: 1.5, zeroXY: true, zeroZ: [2], speedUp: {}, zUp: 0, zDown: 1 } }, { buttons: [1, 2, 3] }, { buttons: "x" },
    { deadman: 9, buttons: { startPause: 9, stop: 9 } }, { deadman: 0, buttons: {} }, { maxFeed: " 1200 ", maxFeedZ: "1e3", deadzone: "  " }])
    run("normalizeConfig", raw);
  const base = gp.defaultConfig();
  for (const [target, btn] of [["deadman", 2], ["deadman", -1], ["deadman", 9], ["home", 4], ["home", 9], ["home", -1], ["zUp", 12], ["stop", 3], ["zDown", 19], ["foo", 1]] as [string, number][])
    run("assignButton", base, target, btn);
  run("assignButton", { deadman: 1, buttons: { stop: 1, home: 2 }, extra: "x" }, "zeroZ", 2);
  run("assignButton", { buttons: { home: 2 } }, "deadman", 2);
  run("assignButton", { deadman: 4 }, "deadman", -5);

  // ---- Gamepad: Stick und Schritte ----
  for (const v of [0, 0.1, 0.15, 0.16, 0.5, 0.8, 1, 1.4, -0.5, -1, -0.15]) for (const dz of [0.15, 0.05, 0.5]) run("stickValue", v, dz);
  for (const [armed, values, dm] of [[[false, false, false], [0, 0.5, 0], true], [[true, false, true], [0.3, 0.5, -1], true], [[true, true, true], [0.3, 0, 1], false],
    [[], [0, -0.2], true], [[true], [0.1, 0.1, 0.1], true]] as [boolean[], number[], boolean][]) run("updateArmed", armed, values, dm);
  for (const stick of [[1, 0, 0], [1, 1, 0], [0.5, -0.5, 1], [0, 0, -1], [0.2, 0.1], [-1, 1, 0.3]]) for (const level of [0, 1, 2, 3, 4, -1, 1.5])
    run("velocity", stick, { maxFeed: 2000, maxFeedZ: 500 }, level);
  for (const [v, caps] of [[[3000, 0, 0], [2500, 2500, 400]], [[1000, 1000, 600], [800, 1200, 400]], [[100, 0, 0], [null, null, null]], [[0, -5000, 0], [0, 1000]],
    [[-2000, 2000, -900], [1000, 1000, 300]], [[50, 50, 50], [-1, 0, 10]], [[], [100]], [[3000, 1500, 0], [1000, 1000, 1000]], [[1500, 3000, 900], [1000, 1000, 800]]]) run("limitToMachine", v, caps);
  for (const [feed, acc] of [[2000, 500], [2000, null], [2000, 0], [2000, -5], [60000, 100], [10, 2000], [500, 1e-3], [0, 300]]) run("lookahead", feed, acc);
  const bed = { w: 300, h: 200 };
  for (const [v, from] of [[[2000, 0, 0], [10, 10, 0]], [[-2000, -1000, 0], [1, 1, -2]], [[2000, 1000, 0], [299.9, 199.9, 0]], [[0, 0, 300], [5, 5, -1]], [[0.001, 0, 0], [0, 0, 0]],
    [[2000, 0, 0], [310, 10, 0]], [[-2000, 0, 0], [-5, 10, 0]], [[1500, -1500, 200], [150, 100, 3]], [[0, 0, 0], [1, 2, 3]], [[1000, 1000], [10, 10]], [[1000, 1000, 1000, 1000], [1, 1, 1, 1]]])
    for (const b of [bed, { w: 0, h: 200 }]) run("planStep", v, from, b);
  run("planStep", [2000, 0, 0], [10, 10, 0], bed, 0.25);
  run("planStep", [2000, 0, 0], [10, 10, 0], bed, 0.03);

  // ---- Gamepad: Regeln ----
  const ctx = { connected: true, protocol: "grbl", state: "Idle", jobActive: false, jobPaused: false, jobLoaded: true, busy: false, dialog: false, focused: true };
  const ctxs = [ctx, { ...ctx, connected: false }, { ...ctx, protocol: "marlin" }, { ...ctx, state: "Alarm" }, { ...ctx, jobActive: true }, { ...ctx, jobActive: true, jobPaused: true },
    { ...ctx, busy: true }, { ...ctx, dialog: true }, { ...ctx, focused: false }, { ...ctx, state: "Jog" }, { ...ctx, state: "Hold" }, { ...ctx, state: "Run" }, { ...ctx, jobLoaded: false },
    { ...ctx, state: "Hold", busy: true }, { ...ctx, jobActive: true, jobPaused: true, dialog: true }, { ...ctx, state: "Alarm", jobActive: true }];
  for (const c of ctxs) {
    run("blockReason", c);
    for (const dm of [true, false]) {
      for (const stick of [[0, 0, 0], [0.2, 0, 0], [0, 0, -1]]) run("isDriving", c, dm, stick);
      for (const a of [...gp.ACTIONS]) run("resolveAction", a, c, dm);
    }
  }
  for (const [state, now, at] of [["Idle", 1000, 800], ["Idle", 1000, 850], ["Idle", 1000, 851], ["Jog", 5000, 0], ["Idle", 0, 0]]) run("canStartDrive", state, now, at);

  // ---- Gedrückt halten: Einstellungen ----
  run("defaultPrefs");
  for (const raw of [null, 7, "x", [], {}, { hold: true, level: "fast" }, { hold: "true", level: "turbo" }, { level: "slow", feeds: { slow: 10, medium: 99999, fast: "1500.6" } },
    { feeds: { slow: null, medium: "", fast: true } }, { feeds: { slow: [400], medium: {}, fast: "abc" } }, { feeds: [1, 2, 3] }, { feeds: "x", level: 3 },
    { feeds: { slow: 49.5, medium: 50.5, fast: 4999.5 } }, { feeds: { slow: -0, medium: " 700 ", fast: 1e400 } }])
    run("normalizePrefs", raw);
  const prefs = hj.defaultPrefs();
  for (const f of [1500, 20, 9000, 1234.5, -3, 0]) run("setLevelFeed", prefs, f);
  run("setLevelFeed", { ...prefs, level: "slow" }, 333);
  run("setLevelFeed", { level: "fast", feeds: { slow: 1 }, extra: 1 }, 700);
  run("setLevelFeed", { level: "fast", feeds: { slow: 1, fast: "x" } }, null);
  run("setLevelFeed", { level: "turbo", feeds: {} }, null);
  for (const [p, f] of [["grbl", "GRBL"], ["grbl", "Marlin"], ["grbl", "Smoothieware"], ["grbl", "FluidNC"], ["marlin", "Marlin"], ["ruida", ""], ["grbl", ""]]) run("holdSupported", p, f);
  const hc = { connected: true, protocol: "grbl", firmware: "grblHAL", state: "Idle", jobActive: false, busy: false, dialog: false, focused: true };
  for (const c of [hc, { ...hc, connected: false }, { ...hc, firmware: "Marlin" }, { ...hc, protocol: "k40" }, { ...hc, state: "Alarm:1" }, { ...hc, state: "Jog" }, { ...hc, state: "Hold:0" },
    { ...hc, jobActive: true }, { ...hc, busy: true }, { ...hc, dialog: true }, { ...hc, focused: false }, { ...hc, state: "" }, { ...hc, state: "Idle:x" }, { ...hc, state: "Door:1", jobActive: true }])
    run("holdBlock", c);
  for (const held of [true, false]) for (const block of [null, "focus"]) for (const driving of [true, false])
    for (const [state, now, at] of [["Idle", 1000, 800], ["Idle", 1000, 900], ["Idle", 1000, 850], ["Jog", 1000, 0]]) run("holdAction", held, block, driving, state, now, at);
  const rc = { driving: false, connected: true, state: "Jog", retries: 1, now: 1300, lastSent: 1000, cancelAt: 1000 };
  for (const o of [rc, { ...rc, driving: true }, { ...rc, connected: false }, { ...rc, retries: 5 }, { ...rc, retries: 4 }, { ...rc, now: 2001 }, { ...rc, now: 2000 }, { ...rc, lastSent: 1101 },
    { ...rc, lastSent: 1100 }, { ...rc, state: "Jog:1" }, { ...rc, state: "Idle" }, { ...rc, state: "Run" }])
    run("shouldRetryCancel", o);

  // ---- Gedrückt halten: Tempo und Grenzen ----
  for (const dir of [[1, 0, 0], [1, -1, 0], [0, 0, 1], [0, 0, -1], [1, 1, 1], [0, 0, 0], [1], [null, 1, 0], ["1", 0, 0], [true, false, 0]])
    for (const [feed, caps] of [[1000, [2000, 2000, 500]], [3000, [1000, 2500, undefined]], [5000, [undefined, undefined, undefined]], [0, [1, 1, 1]], [-5, []], [800, [500, 500]]] as [number, unknown[]][])
      run("holdVelocity", dir, feed, caps);
  for (const [v, acc] of [[[1000, 0, 0], [100, 100, 50]], [[1000, 1000, 0], [100, 400, 50]], [[0, 0, 300], [100, 100, 20]], [[1000, 0, 0], [undefined, 100, 50]], [[0, 0, 0], [100, 100, 100]],
    [[600, 0, 300], [0, 0, 50]], [[3000, 3000, 0], [1000, 2000, 1]]] as [number[], unknown[]][]) run("aheadMs", v, acc);
  const env = { travel: [300, 200, 80], homeDirMask: 0, pulloff: 1, homed: true, mpos: [-150, -100, -5], wpos: [150, 100, 10] };
  for (const e of [env, { ...env, homed: false }, { ...env, homeDirMask: 3, mpos: [150, 100, -5] }, { ...env, homeDirMask: 4, mpos: [-1, -1, 1] }, { ...env, travel: [0, -5, 80] },
    { ...env, mpos: [-400, 50, 0.4] }, { ...env, pulloff: 3, mpos: [-3.5, -4.6, 2] }, { ...env, pulloff: undefined }, { ...env, pulloff: null, homeDirMask: 7 }, { ...env, wpos: [1] },
    { ...env, homeDirMask: 4294967301 }])
    run("travelBox", e);
  const boxes = hj.travelBox(env);
  for (const [v, from] of [[[3000, 0, 0], [295, 10, 0]], [[0, 0, 600], [10, 10, 14.5]], [[0, 0, -600], [10, 10, -69.5]], [[-3000, -3000, 0], [0.5, 0.5, 0]], [[1000, 0, 0], [10, 10, 0]],
    [[0, 3000, 0], [10, 199.95, 0]], [[0, 0, 600], [10, 10, 30]], [[1000, 1000, 1000], [1, 1, 1]], [[0, 0, 0], [5, 5, 5]], [[3000, 0, 0], [301, 10, 0]],
    [[1000, -700, 300], [10.12345, 3.33333, 0.0004]]])
    for (const bx of [boxes, [null, null, null], [[0, 100], null, [-5, 5]], []]) run("planHoldStep", v, from, bed, bx);
  run("planHoldStep", [3000, 0, 0], [295, 10, 0], bed, boxes, 0.3);
  for (const cmd of ["X1", "X-1", "X1 Y-1", "Z-1", "Y+1", "X01", "X2", "X1.5", "x1", "  Y1   Z-1  ", "", "X1 X-1", "Q1 X1", "Z-01abc", "X 1", "X 1", "Y-"]) run("dirFromCmd", cmd);

  assert.ok(cases.length >= 600, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/jogRulesRust.test.ts after a wanted change");
});
