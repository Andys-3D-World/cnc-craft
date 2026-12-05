// Tests für die Referenzfahrt beim Verbinden (Issue #15) – laufen mit `npm test`
import { test } from "node:test";
import assert from "node:assert/strict";
import { autoHomeStep, type AutoHomeContext } from "../src/connectHome.ts";

const base: AutoHomeContext = { wanted: true, switched: false, grbl: true, connected: true, setting22: "1", state: "Idle", jobActive: false };

test("Haken gesetzt, neue Verbindung, Maschine steht: erst fragen", () => {
  assert.equal(autoHomeStep(base), "ask");
  assert.equal(autoHomeStep({ ...base, state: "Alarm" }), "ask");
  assert.equal(autoHomeStep({ ...base, state: "Alarm:1" }), "ask");
  assert.equal(autoHomeStep({ ...base, state: "" }), "ask");
});

test("kein Haken, Maschinenwechsel, kein GRBL oder getrennt: nichts tun", () => {
  assert.equal(autoHomeStep({ ...base, wanted: false }), "skip");
  assert.equal(autoHomeStep({ ...base, switched: true }), "skip");
  assert.equal(autoHomeStep({ ...base, grbl: false }), "skip");
  assert.equal(autoHomeStep({ ...base, connected: false }), "skip");
});

test("$22=0 oder Maschine in Bewegung / Job: nicht fahren", () => {
  assert.equal(autoHomeStep({ ...base, setting22: "0" }), "off22");
  assert.equal(autoHomeStep({ ...base, setting22: undefined }), "ask");
  assert.equal(autoHomeStep({ ...base, state: "Jog" }), "busy");
  assert.equal(autoHomeStep({ ...base, state: "Run" }), "busy");
  assert.equal(autoHomeStep({ ...base, state: "Hold:0" }), "busy");
  assert.equal(autoHomeStep({ ...base, jobActive: true }), "busy");
});
