// Re-import, carrying out the plan: TypeScript (applyPlan in src/reimportApply.ts) and Rust (src-tauri/src/reimportapply.rs)
// must give the same lists, changed flags, selected ids and counts. The projects and files are those of the plan twin
// (fixtures/reimport-cases.json.gz); here each plan is carried out with several choices. New ids come from a counter and
// are handed to Rust in the same order. Pinned in fixtures/reimportapply-cases.json.gz; `cargo test same_reimport_apply`.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/reimportApplyRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { planReimport } from "../src/reimportMatch.ts";
import { defaultChoices, type Choices } from "../src/reimportApply.ts";
import { applyWithIds, choicesForRust } from "../src/reimportApplyRust.ts";
import { linkClones, refreshLinks, shapeIndex } from "../src/linkedCopies.ts";
import { translateShape } from "../src/shapeTransform.ts";

const file = new URL("./fixtures/reimportapply-cases.json.gz", import.meta.url);
const copy = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));
const plans: { job: { lists: { shapes: any[] }[]; file: any[]; source: string; tol?: number; unit?: "before" | "file" } }[] =
  JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/reimport-cases.json.gz", import.meta.url))).toString()).plans;

test("re-import apply: pinned result for Rust (reimportapply-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  let n = 0;
  const run = (name: string, lists: any[][], plan: any, ch: Choices, source: string) => {
    const before = JSON.stringify(lists);
    const { r, ids } = applyWithIds(copy(lists), plan, ch, source, () => "n" + n++);
    assert.equal(JSON.stringify(lists), before, "applyPlan must not change its input");
    cases.push({ name, job: { lists: copy(lists), plan: copy(plan), choices: choicesForRust(ch), source, ids }, want: copy(r) });
  };
  plans.forEach(({ job }, k) => {
    const lists = job.lists.map(l => copy(l.shapes));
    // Stege, Startpunkt und Maß-Bindungen an der Außenkontur: wandern mit der Geometrie, Bindungen werden gelockert
    const outer = lists[0].find((x: any) => x.type === "polyline" && x.closed);
    if (outer && k % 3 === 1) { outer.tabPts = [0.7, "0.1", 0, 0.35]; outer.cutStart = 0.42; outer.cons = [{ force: true, lastRef: 5, d: 10 }, 7, { k: 1 }]; }
    const plan = planReimport(copy(job.lists), copy(job.file), { source: job.source, tol: job.tol, unit: job.unit });
    const name = `plan ${k}`;
    run(`${name}: default choices`, lists, plan, defaultChoices(plan), job.source);
    const all: Choices = { changed: true, added: true, gone: true, skip: new Set(), off: new Set(), unclear: new Map(), openNew: true };
    plan.items.filter(i => i.kind === "unclear").forEach((i, q) => {
      // jede dritte Wahl ist keine der Möglichkeiten (wird übergangen)
      if (q % 3 === 2) all.unclear.set(i.id, Math.max(-1, ...(i.cands ?? [])) + 1);
      else if (q % 2 === 0 && i.cands?.length) all.unclear.set(i.id, i.cands[0]); else all.unclear.set(i.id, "gone");
    });
    run(`${name}: everything`, lists, plan, all, job.source);
    if (k % 4 === 0) {
      const some: Choices = { ...all, skip: new Set(plan.clusters.length > 1 ? [1] : []), off: new Set(plan.items.slice(0, 2).map(i => i.id)), openNew: false, gone: false };
      run(`${name}: parts left out`, lists, plan, some, job.source);
    }
  });
  // ---- mit verknüpften Kopien von Teil A: Kopien gehen mit weggefallenen Formen, bekommen neue Formen, folgen Änderungen ----
  plans.forEach(({ job }, k) => {
    if (k % 3) return;
    const lists = job.lists.map(l => copy(l.shapes));
    const src = lists[0].filter((x: any) => x.groupId === "A" && !x.link);
    if (!src.length) return;
    const clones = src.map((x: any, i: number) => { const c = copy(x); c.id = `c${k}_${i}`; c.groupId = "A2"; delete c.imp; translateShape(c, 500, 40); return c; });
    const clones2 = src.map((x: any, i: number) => { const c = copy(x); c.id = `d${k}_${i}`; c.groupId = "A3"; delete c.imp; translateShape(c, 500, 200); return c; });
    linkClones(src, clones);
    linkClones(src, clones2);
    // die Originale tragen den Rahmen, in dem die Kopien gelegt wurden
    if (k % 2 === 0) src.forEach((x: any) => { x.linkFrame = [1, 0, 0, 1, 3, 4]; });
    const list = [...lists[0], ...clones, ...clones2];
    refreshLinks(list, shapeIndex([list]));
    lists[0] = list;
    const plan = planReimport(lists.map(shapes => ({ shapes: copy(shapes) })), copy(job.file), { source: job.source, tol: job.tol, unit: job.unit });
    const all: Choices = { changed: true, added: true, gone: true, skip: new Set(), off: new Set(), unclear: new Map(), openNew: true };
    run(`plan ${k} with copies: everything`, lists, plan, all, job.source);
    run(`plan ${k} with copies: default`, lists, plan, defaultChoices(plan), job.source);
  });

  // ---- ein ganz neues Teil in der Datei (eigene Gruppe) und neue Formen in einem Teil mit gemischten Gruppen ----
  plans.forEach(({ job }, k) => {
    if (k % 5) return;
    const file = copy(job.file);
    const like = file.find((x: any) => x.type === "circle") ?? file[0];
    if (!like) return;
    const extra = [0, 1].map(i => { const c = copy(like); c.id = `new${k}_${i}`; c.groupId = "NEWPART"; translateShape(c, 900 + i * 30, 900); delete c.imp; return c; });
    const lists = job.lists.map(l => copy(l.shapes));
    lists[0].forEach((x: any, i: number) => { if (x.groupId === "A" && i % 2) x.groupId = "A_alt"; });
    const plan = planReimport(lists.map(shapes => ({ shapes: copy(shapes) })), [...file, ...extra], { source: job.source, tol: job.tol, unit: job.unit });
    const all: Choices = { changed: true, added: true, gone: true, skip: new Set(), off: new Set(), unclear: new Map(), openNew: true };
    run(`plan ${k}: new part`, lists, plan, all, job.source);
  });

  assert.ok(cases.length >= 60, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/reimportApplyRust.test.ts after a wanted change");
});
