// Editing a generator run again: tagging, checking, carrying settings over and replacing are only in Rust now
// (src-tauri/src/genrun.rs; the window asks it in genRunRust.ts). The pinned answers were recorded from the former
// TypeScript (src/editor/genRun.ts, removed 9.12.2026); tests/camParts.ts gives the old names on Rust. The run id is random in the window (newId); here it is replaced
// by a fixed one after each run, so the pinned file stays the same. Pinned in tests/fixtures/genrun-cases.json.gz;
// `cargo test same_generator_runs` runs the same jobs in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/genRunRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { roleOf } from "../src/editor/genRun.ts";
import { carrySettings, checkRun, replaceRun, tagRun } from "./camParts.ts";
import { createCircle, createPolyline, MM_TO_PIXEL as PX, rotateShape, translateShape } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/genrun-cases.json.gz", import.meta.url);
const copy = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));
let n = 0, runs = 0;
const P = (l: [number, number][]) => l.map(([x, y]) => ({ x: x * PX, y: y * PX }));
const poly = (l: [number, number][], closed = true, extra: Record<string, any> = {}) => ({ ...createPolyline(P(l), closed, closed ? "outside" : "on-line"), id: "s" + ++n, ...extra });
const rect = (x0: number, y0: number, x1: number, y1: number, extra: Record<string, any> = {}) => poly([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], true, extra);
const circle = (x: number, y: number, r: number, extra: Record<string, any> = {}) => ({ ...createCircle(x * PX, y * PX, r * PX, "inside"), id: "s" + ++n, ...extra });
/** zufällige Lauf-Kennung durch eine feste ersetzen (überall im Text) */
const fix = (v: unknown, id: string | null, to: string) => (id ? JSON.parse(JSON.stringify(v).split(JSON.stringify(id)).join(JSON.stringify(to))) : copy(v));
/** ein Lauf eines „Generators“: Platte mit Löchern in einer Gruppe, dazu eine Ritz-Linie */
const part = (w: number, h: number, holes: number, dx = 0) => [
  rect(dx, 0, dx + w, h, { groupId: "g" + runs }),
  ...Array.from({ length: holes }, (_, i) => circle(dx + 10 + i * 12, h / 2, 3, { groupId: "g" + runs })),
  poly([[dx + 2, 2], [dx + w - 2, 2]], false, { isScore: true })
];
const SETTINGS = { w: 80, h: 40, holes: 3, label: "Platte", nested: { a: [1, 2, { b: true }], c: "x" } };
function tagged(shapes: any[], settings: any = SETTINGS) {
  const id = tagRun(shapes, "plate", settings);
  return fix(shapes, id, "RUN" + ++runs);
}

test("generator runs: pinned result for Rust (genrun-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const want = <T,>(f: () => T) => { try { return f(); } catch { return { error: true }; } };

  // ---- kennzeichnen ----
  const tag = (name: string, made: any[], settings: any) => {
    const job = { op: "tag", made: copy(made), type: "plate", settings: copy(settings) };
    const m = copy(made);
    const id = want(() => tagRun(m, "plate", settings));
    const to = "TAG" + cases.length;
    cases.push({ name: "tag: " + name, job: { ...job, id: typeof id === "string" ? to : id }, want: typeof id === "string" ? fix({ id, made: m }, id, to) : (id && (id as any).error ? id : { id, made: m }) });
  };
  tag("plate", part(80, 40, 3), SETTINGS);
  tag("odd settings", part(30, 20, 1), { n: NaN, inf: Infinity, s: "x".repeat(5000), deep: { a: { b: { c: { d: { e: { f: 1 } } } } } }, list: Array.from({ length: 1200 }, (_, i) => i), constructor: 5, prototype: 1, u: undefined, z: null });
  tag("too big settings", part(30, 20, 1), { big: "y".repeat(3990), more: Array.from({ length: 10 }, () => "z".repeat(3990)) });
  tag("settings not an object", part(30, 20, 1), [1, 2]);
  // Grenzfälle aus einer Fehlerprüfung: knapp über (36 000 Zeichen) und knapp unter der Grenze von 32 000 Zeichen
  tag("settings just over the limit", part(30, 20, 1), Object.fromEntries(Array.from({ length: 9 }, (_, i) => ["k" + i, "y".repeat(3990)])));
  tag("settings just under the limit", part(30, 20, 1), Object.fromEntries(Array.from({ length: 7 }, (_, i) => ["k" + i, "y".repeat(3990)])));
  tag("nothing made", [], SETTINGS);
  tag("image and turned shapes", [{ id: "img1", type: "image", points: P([[0, 0], [20, 0], [20, 10], [0, 10]]), x: 0, y: 0, w: 40, h: 20, rotation: 0, img: { src: "" } }, rect(30, 0, 50, 10, { rotation: 0.3 })], SETTINGS);
  tag("image without points", [{ id: "img2", type: "image", x: 0, y: 0, w: 40, h: 20 }], SETTINGS);
  tag("odd fields", [{ id: "q1", type: "rect", x: "5", y: null, w: 10, h: "3" }, { id: "q2", type: "circle", x: 1, y: 2, w: 3, h: 3 }], { a: 1 });

  // ---- prüfen ----
  const check = (name: string, parts: any[]) => cases.push({ name: "check: " + name, job: { op: "check", parts: copy(parts) }, want: copy(want(() => checkRun(parts))) });
  const base = () => tagged(part(80, 40, 3));
  check("untouched", base());
  check("moved as a whole", base().map((s: any) => { translateShape(s, 33, -12); return s; }));
  check("turned as a whole", (() => { const r = base(); r.forEach((s: any) => rotateShape(s, 50, 30, 0.5)); return r; })());
  check("one part moved", (() => { const r = base(); translateShape(r[1], 5, 0); return r; })());
  check("a point edited", (() => { const r = base(); r[0].points[1].x += 20; return r; })());
  check("group changed and lost", (() => { const r = base(); r[1].groupId = "other"; delete r[2].groupId; return r; })());
  check("missing and doubled", (() => { const r = base(); r.splice(1, 1); r.push(copy(r[0])); return r; })());
  check("broken gen", (() => { const r = base(); r[0].gen.i = 1.5; r[1].gen.id = ""; r[2].gen = "x"; r[3].gen.n = 0; return r; })());
  check("nothing", []);
  check("tiny turn", (() => { const r = base(); r.forEach((s: any) => rotateShape(s, 0, 0, 0.0005)); return r; })());
  // Grenzfälle aus einer Fehlerprüfung
  check("small run turned", (() => { const r = tagged(part(10, 6, 0)); r.forEach((s: any) => rotateShape(s, 5, 5, 0.5)); return r; })());
  check("one part moved a little", (() => { const r = base(); translateShape(r[1], 1, 0); return r; })());
  check("a point nudged", (() => { const r = base(); r[0].points[1].x += 0.3; return r; })());
  check("an anchor point edited", (() => { const r = base(); r[0].points[0].x += 20; return r; })());
  check("image without points", [{ id: "i9", type: "image", gen: { id: "RUNX", type: "plate", i: 0, n: 1, s: {}, r: "", f: [4, 1], p: [0, 0] } }]);

  // ---- bearbeiten: übertragen, ersetzen, kennzeichnen ----
  const edit = (name: string, old: any[], made: any[], all: any[], angle: number, settings: any) => {
    const roles = made.map(roleOf);
    const job = { op: "edit", old: copy(old), made: copy(made), all: copy(all), angle, type: "plate", settings: copy(settings ?? null), roles };
    const st = { shapes: all };
    const r = want(() => {
      carrySettings(old, made);
      st.shapes = replaceRun(st.shapes, new Set(old.map((s: any) => s.id)), made, angle);
      return settings ? tagRun(made, "plate", settings, roles) : null;
    });
    const to = "EDIT" + cases.length;
    if (r && typeof r === "object") { cases.push({ name: "edit: " + name, job: { ...job, id: null }, want: r }); return; }
    cases.push({ name: "edit: " + name, job: { ...job, id: r ? to : null }, want: fix({ list: st.shapes, made, id: r }, r, to) });
  };
  {
    const old = tagged(part(80, 40, 3, 100));
    old[0].millingDepth = -6; old[0].toolId = "t2"; old[1].millingMode = "pocket"; old[2].tabN = 4;
    const other = rect(0, 0, 10, 10);
    edit("same structure", old, part(90, 45, 3), [other, ...old, rect(300, 0, 310, 10)], 0, SETTINGS);
  }
  {
    const old = tagged(part(80, 40, 3, 100));
    old.forEach((s: any) => { if (s.type === "circle") s.millingDepth = -3; });
    edit("more holes (by role)", old, part(80, 40, 5), [...old], 0, { ...SETTINGS, holes: 5 });
  }
  {
    const old = tagged(part(80, 40, 3, 100));
    old[1].millingDepth = -2; old[2].millingDepth = -4; // Löcher verschieden → nichts übertragen
    edit("roles disagree", old, part(80, 40, 2), [rect(0, 0, 5, 5), ...old], 0, SETTINGS);
  }
  {
    const old = tagged(part(80, 40, 3, 100));
    old.forEach((s: any) => rotateShape(s, 140, 20, 0.4));
    edit("turned run", old, part(70, 40, 3), [...old], 0.4, SETTINGS);
  }
  {
    // Grenzfall: die erste alte Form hat einen anderen Wert als die neuen Formen (sonst sieht man nicht, ob übertragen wurde)
    const old = tagged(part(80, 40, 3, 100));
    old[1].millingDepth = -5; old[2].millingDepth = -4; old[1].toolId = "t5";
    edit("roles disagree, first differs", old, part(80, 40, 2), [...old], 0, SETTINGS);
  }
  {
    const old = tagged(part(60, 30, 2, 50));
    edit("no settings", old, part(60, 30, 2), [...old, circle(0, 0, 2)], 0, null);
  }
  {
    const old = tagged([{ id: "imgA", type: "image", points: P([[0, 0], [20, 0], [20, 10], [0, 10]]), x: 0, y: 0, w: 40, h: 20, rotation: 0,
      img: { src: "old", pw: 10, ph: 5, mask: [[{ u: 0, v: 0 }]], interval: 0.2, adjust: { contrast: 30 } } }]);
    const made = [{ id: "imgB", type: "image", points: P([[0, 0], [30, 0], [30, 15], [0, 15]]), x: 0, y: 0, w: 60, h: 30, rotation: 0, img: { src: "new", pw: 20, ph: 10 } }];
    edit("image keeps engraving settings", old, made, [...old], 0, SETTINGS);
  }
  {
    const old = tagged(part(80, 40, 3, 100));
    edit("old parts not in the list", old, part(80, 40, 3), [rect(0, 0, 5, 5)], 0, SETTINGS);
  }

  assert.ok(cases.length >= 20, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/genRunRust.test.ts after a wanted change");
});
