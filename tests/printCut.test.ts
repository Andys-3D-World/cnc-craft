// Print & Cut: zwei Passmarken (nur in Rust, editmath.rs) – laufen mit `npm test`
import { test } from "node:test";
import assert from "node:assert/strict";
import { markAlign } from "./camParts.ts";

const P = (x: number, y: number) => ({ x, y });
const near = (a: number, b: number, e = 1e-6) => assert.ok(Math.abs(a - b) < e, `${a} ≠ ${b}`);

test("Nur verschoben: Marken landen genau auf den Messpunkten", () => {
  const { fit, problem, moved } = markAlign(P(10, 10), P(110, 10), P(25, 40), P(125, 40), 1, [P(10, 10), P(110, 10)]);
  near(fit.angle, 0);
  near(moved[0].x, 25);
  near(moved[1].y, 40);
  assert.equal(problem, "");
});

test("Verdreht um 3°: beide Marken treffen, auch ein Punkt daneben dreht mit", () => {
  const rad = (3 * Math.PI) / 180;
  const c = Math.cos(rad), s = Math.sin(rad);
  const rot = (p: { x: number; y: number }) => P(5 + p.x * c - p.y * s, 7 + p.x * s + p.y * c);
  const a1 = P(0, 0), a2 = P(200, 100), q = P(50, 150);
  const { fit, moved } = markAlign(a1, a2, rot(a1), rot(a2), 1, [a1, a2, q]);
  near(fit.angle, rad);
  [a1, a2, q].forEach((p, i) => {
    near(moved[i].x, rot(p).x);
    near(moved[i].y, rot(p).y);
  });
  near(fit.lengthError, 0);
});

test("Längenfehler verteilt sich auf beide Marken und wird gemeldet", () => {
  const { fit, problem, moved } = markAlign(P(0, 0), P(100, 0), P(-0.5, 0), P(100.5, 0), 1, [P(0, 0), P(100, 0)]);
  near(fit.lengthError, 1);
  near(moved[0].x, 0, 1e-9);
  near(moved[1].x, 100);
  assert.equal(problem, "");
});

test("Zu nah beieinander oder falsche Marke: wird abgelehnt", () => {
  assert.equal(markAlign(P(0, 0), P(5, 0), P(0, 0), P(5, 0)).problem, "tooClose");
  assert.equal(markAlign(P(0, 0), P(100, 0), P(0, 0), P(120, 0)).problem, "lengthOff");
  // in Welt-Pixeln (2 je mm): 15 Pixel sind nur 7,5 mm
  assert.equal(markAlign(P(0, 0), P(15, 0), P(0, 0), P(15, 0), 2).problem, "tooClose");
  assert.equal(markAlign(P(0, 0), P(25, 0), P(0, 0), P(25, 0), 2).problem, "");
});

test("Drehung über die halbe Runde bleibt im Bereich", () => {
  const { fit, moved } = markAlign(P(0, 0), P(100, 0), P(100, 0), P(0, 0), 1, [P(0, 0)]);
  near(Math.abs(fit.angle), Math.PI);
  near(moved[0].x, 100);
});

test("Marken-Reihenfolge: links zuerst, sonst unten", () => {
  const order = (a: { x: number; y: number }, b: { x: number; y: number }) => markAlign(a, b, a, b).order;
  assert.deepEqual(order(P(50, 0), P(10, 90)), [1, 0]);
  assert.deepEqual(order(P(10, 90), P(10, 5)), [1, 0]);
  assert.deepEqual(order(P(10, 5), P(10, 90)), [0, 1]);
});
