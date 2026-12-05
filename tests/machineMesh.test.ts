import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { beamMesh, bedMesh, carriageMesh, clampMesh, gantryMesh, headMesh, rollers, rotaryChuck, rotaryFixed } from "../src/sim/machineMesh.ts";

const check = (m: Float32Array, name: string) => {
  assert.ok(m.length % 30 === 0 && m.every(Number.isFinite), name);
  for (let i = 0; i < m.length; i += 10) { const n = Math.hypot(m[i + 3], m[i + 4], m[i + 5]); assert.ok(Math.abs(n - 1) < 1e-4, `${name} Normale ${n}`); assert.ok(m[i + 9] > 0 && m[i + 9] <= 1); }
};
const range = (m: Float32Array, k: number) => { let a = Infinity, b = -Infinity; for (let i = k; i < m.length; i += 10) { a = Math.min(a, m[i]); b = Math.max(b, m[i]); } return [a, b]; };

test("beds lie under the stock, also for very large machines", () => {
  for (const k of ["mill", "laser", "plasma"] as const) for (const [w, h] of [[300, 180], [3000, 1500], [40, 40]]) {
    const m = bedMesh(k, w, h, 12);
    check(m, k);
    assert.ok(range(m, 2)[1] < -11.9, k + " " + range(m, 2)[1]);
    assert.ok(m.length < 400000, k + " zu groß " + m.length);
  }
});
test("gantry and carriage stay behind the tool and above the stock's middle", () => {
  for (const k of ["mill", "laser", "plasma"] as const) { const g = gantryMesh(k, 300, 10, 60), c = carriageMesh(k, 60); check(g, k); check(c, k); assert.ok(range(g, 1)[0] > 10 && range(c, 1)[0] > 10); assert.ok(range(c, 2)[0] > 0); }
});
test("clamps: height, winding and degenerate outlines", () => {
  const sq = [{ x: 0, y: 0 }, { x: 20, y: 0 }, { x: 20, y: 10 }, { x: 0, y: 10 }];
  for (const pts of [sq, sq.slice().reverse(), [...sq, sq[0]]]) {
    const m = clampMesh([{ pts, height: 15 }], 8);
    check(m, "clamp"); assert.deepEqual(range(m, 2), [-8, 15]); assert.deepEqual(range(m, 0), [0, 20]);
    // Seitenflächen zeigen nach außen
    for (let i = 0; i < m.length; i += 10) if (m[i + 5] === 0) assert.ok((m[i] - 10) * m[i + 3] + (m[i + 1] - 5) * m[i + 4] > 0);
  }
  assert.equal(clampMesh([{ pts: [{ x: 0, y: 0 }, { x: 1, y: 0 }], height: 3 }], 5).length, 0);
  assert.equal(clampMesh([], 5).length, 0);
});
test("rotary: the chuck holds outside the stock, the rollers touch it from below", () => {
  for (const R of [3, 25, 120]) {
    const c = rotaryChuck(0, R); check(c, "chuck"); assert.ok(range(c, 0)[1] <= 0);
    check(rotaryFixed(0, 100, R), "fixed");
    const r = rollers(0, 100, R, 30); check(r, "rollers");
    let min = Infinity; for (let i = 0; i < r.length; i += 10) { const d = Math.hypot(r[i + 1], r[i + 2]); if (r[i] > 0 === r[i] < 100) min = Math.min(min, d); min = Math.min(min, d); }
    assert.ok(min >= R - 0.3, `Rolle im Teil: ${min} < ${R}`); assert.ok(min <= R + 1.5, `Rolle berührt nicht: ${min} > ${R}`);
  }
});

// Twin: src-ui/machmesh.rs builds the same meshes in Rust (simulation with the "Rust" switch). Both are checked against
// machmesh-cases.json: count, sum and every so-many-th number. UPDATE_FIXTURES=1 writes it anew from this TypeScript.

const twinCases = (): { name: string; spec: any; mesh: Float32Array }[] => {
  const out: { name: string; spec: any; mesh: Float32Array }[] = [];
  for (const kind of ["mill", "laser", "plasma"] as const) {
    for (const [w, h, t] of [[300, 180, 12], [3000, 1500, 18], [40, 40, 3]]) out.push({ name: "bed", spec: { kind, w, h, t }, mesh: bedMesh(kind, w, h, t) });
    for (const [w, t, head] of [[300, 10, 60], [800, 4, 140]]) out.push({ name: "gantry", spec: { kind, w, t, head }, mesh: gantryMesh(kind, w, t, head) });
    out.push({ name: "carriage", spec: { kind, head: 90 }, mesh: carriageMesh(kind, 90) });
  }
  const sq = [{ x: 0, y: 0 }, { x: 20, y: 0 }, { x: 20, y: 10 }, { x: 0, y: 10 }];
  const ell = [{ x: 5, y: 5 }, { x: 60, y: 5 }, { x: 60, y: 15 }, { x: 15, y: 15 }, { x: 15, y: 40 }, { x: 5, y: 40 }, { x: 5, y: 5 }];
  for (const zones of [[{ pts: sq, height: 15 }], [{ pts: sq.slice().reverse(), height: 2 }, { pts: ell, height: 9.5 }]])
    out.push({ name: "clamps", spec: { t: 8, zones }, mesh: clampMesh(zones, 8) });
  for (const r of [3, 25, 120]) {
    out.push({ name: "chuck", spec: { x0: 4, r }, mesh: rotaryChuck(4, r) });
    out.push({ name: "fixed", spec: { x0: 4, x1: 150, r }, mesh: rotaryFixed(4, 150, r) });
    out.push({ name: "rollers", spec: { x0: 0, x1: 150, r, dia: 30 }, mesh: rollers(0, 150, r, 30) });
  }
  for (const kind of ["laser", "plasma"] as const) {
    const h = headMesh(kind), m = new Float32Array(2 + h.solid.length + h.ghost.length);
    m[0] = h.solid.length / 10; m[1] = h.ghost.length / 10; m.set(h.solid, 2); m.set(h.ghost, 2 + h.solid.length);
    out.push({ name: "head", spec: { kind }, mesh: m });
    out.push({ name: "beam", spec: { kind }, mesh: beamMesh(kind) });
  }
  return out;
};

test("machine meshes: TypeScript matches the pinned numbers the Rust twin is checked against", () => {
  const now = twinCases().map(({ name, spec, mesh }) => {
    const step = Math.max(1, Math.floor(mesh.length / 300));
    let sum = 0;
    for (const v of mesh) sum += v;
    const at: [number, number][] = [];
    for (let i = 0; i < mesh.length; i += step) at.push([i, mesh[i] === 0 ? 0 : mesh[i]]);   // −0 kommt aus JSON als 0
    return { name, spec, n: mesh.length, sum: Number(sum.toPrecision(12)), at };
  });
  const file = new URL("fixtures/machmesh-cases.json", import.meta.url);
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, JSON.stringify(now) + "\n");
  const pinned = JSON.parse(readFileSync(file, "utf8"));
  assert.equal(pinned.length, now.length);
  for (let k = 0; k < now.length; k++) {
    const a = now[k], b = pinned[k];
    assert.equal(a.n, b.n, `${a.name} ${JSON.stringify(a.spec)}`);
    assert.ok(Math.abs(a.sum - b.sum) <= 1e-6 * Math.max(1, Math.abs(b.sum)), `${a.name} sum`);
    assert.deepEqual(a.at, b.at, `${a.name} ${JSON.stringify(a.spec)}`);
  }
});
