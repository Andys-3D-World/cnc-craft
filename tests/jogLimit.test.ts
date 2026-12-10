// Tests für die Grenze beim manuellen Fahren – laufen mit `npm test`
import { test } from "node:test";
import assert from "node:assert/strict";
import "./rustGen.ts"; // loads the WebAssembly
import { clampJog as clampOrNull, jogBed as bedOrNull, travelBox, clampAxis } from "../src/jogRulesRust.ts"; // only in Rust (jogrules.rs)

const clampJog = (p: number[], d: number[], b: { w: number; h: number }) => clampOrNull(p, d, b)!;
const jogBed = (b: { w: number; h: number }, m: number[], w: number[]) => bedOrNull(b, m, w)!;

const bed = { w: 205, h: 300 };

test("Schritt über den Bettrand wird bis zum Rand gekürzt", () => {
  const r = clampJog([150, 10, 0], [100, 0, 0], bed);
  assert.deepEqual(r.delta, [55, 0, 0]);
  assert.deepEqual(r.clamped, [0]);
  assert.deepEqual(clampJog([5, 10, 0], [0, -100, 0], bed).delta, [0, -10, 0]);
});

test("innerhalb des Betts und Z bleiben unverändert", () => {
  const r = clampJog([100, 100, 0], [10, -10, -50], bed);
  assert.deepEqual(r.delta, [10, -10, -50]);
  assert.deepEqual(r.clamped, []);
});

test("am Rand geht es nicht weiter, außerhalb nur zurück Richtung Bett", () => {
  assert.deepEqual(clampJog([205, 0, 0], [10, 0, 0], bed).delta, [0, 0, 0]);
  assert.deepEqual(clampJog([250, 0, 0], [10, 0, 0], bed).delta, [0, 0, 0]);
  assert.deepEqual(clampJog([250, 0, 0], [-10, 0, 0], bed).delta, [-10, 0, 0]);
  assert.deepEqual(clampJog([-20, 0, 0], [-10, 0, 0], bed).delta, [0, 0, 0]);
});

test("eigener Nullpunkt: diese Achse ohne Bett-Grenze, ins Minus fahren geht (Issue #14)", () => {
  // Nullpunkt in X und Y aufs Material gesetzt: Werkstück 0/0 steht bei Maschine 120/80
  const b = jogBed(bed, [120, 80, -5], [0, 0, -5]);
  assert.deepEqual(b, { w: 0, h: 0 });
  assert.deepEqual(clampJog([0, 0, 0], [-10, -10, 0], b).delta, [-10, -10, 0]);
  // nur X verschoben: Y bleibt begrenzt
  const bx = jogBed(bed, [120, 0, 0], [0, 0, 0]);
  assert.deepEqual(bx, { w: 0, h: 300 });
  assert.deepEqual(clampJog([0, 0, 0], [-10, -10, 0], bx).delta, [-10, 0, 0]);
});

test("ohne eigenen Nullpunkt bleibt die Bett-Grenze, Z-Versatz zählt nicht", () => {
  assert.deepEqual(jogBed(bed, [10, 20, 3], [10, 20, -7]), bed);
  assert.deepEqual(jogBed(bed, [10.0004, 20, 0], [10, 20, 0]), bed); // Rundung der Anzeige
});

test("Verfahrweg ganz außerhalb des Betts: nur der Verfahrweg gilt, nie beide Richtungen gesperrt (Issue #16)", () => {
  const b5 = { w: 500, h: 500 };
  const env = (y: number, unsure = false) => ({ travel: [500, 500, 80], homeDirMask: 1, pulloff: NaN, homed: true, unsure, mpos: [0, y, 0], wpos: [0, y, 0] });
  const move = (y: number, d: number, unsure: boolean) => {
    const box = travelBox(env(y, unsure))!, p = [0, y, 0];
    const v = clampJog(p, [0, d, 0], bedOrNull(b5, p, p, box)!).delta[1];
    return box[1] && v ? clampAxis(y, v, box[1][0], box[1][1]) : v;
  };
  // referenziert (−500 … 0): am Ende weg vom Schalter, nie hinein
  assert.equal(move(0, 10, false), 0);
  assert.equal(move(0, -10, false), -10);
  // FluidNC ohne gesehene Referenzfahrt: nahe 0 gilt das Bett 0 … 500
  assert.equal(move(0, 10, true), 10);
  assert.equal(move(0, -10, true), 0);
  // deutlich im Minus: auch dann bleibt der Verfahrweg
  assert.equal(move(-5, 10, true), 4.8);
});
