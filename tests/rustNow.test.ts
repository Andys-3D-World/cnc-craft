// Rust as WebAssembly in the window (src-wasm, the same files as src-tauri/src; loaded by src/wasm/rustNow.ts): the
// instant answers must be the same as the window's own calculation. Built by `npm run build:wasm` (npm run dev/build do it);
// without the built file the test is skipped.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { loadRustNow, rustNow, rustNowRaw, rustNowReady } from "../src/wasm/rustNow.ts";
import { allIntersections, perpFeet, primXY, quadrants, tangentPts, type Prim } from "../src/editor/snapGeom.ts";

const file = new URL("../public/wasm/cnc_core.wasm", import.meta.url);

test("Rust in WebAssembly: snap points like snapGeom.ts", { skip: !existsSync(file) && "public/wasm/cnc_core.wasm not built" }, async () => {
  assert.ok(await loadRustNow(readFileSync(file)), "loaded");
  assert.ok(rustNowReady());
  let seed = 7;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648) * 200 - 100;
  for (let k = 0; k < 40; k++) {
    const prims: Prim[] = [];
    for (let i = 0; i < 6; i++) {
      if (i % 3 === 2) prims.push({ k: "circ", c: { x: rnd(), y: rnd() }, r: Math.abs(rnd()) / 2 + 1, id: "c" + i, ...(k % 3 ? { a0: rnd() / 30, sweep: rnd() / 20 } : {}) });
      else prims.push({ k: "seg", a: { x: rnd(), y: rnd() }, b: { x: rnd(), y: rnd() }, id: "s" + i, i });
    }
    const from = k % 2 ? { x: rnd(), y: rnd() } : undefined;
    const r = rustNow<any>("snap_check", { job: { kind: "snap", prims: prims.map(primXY), ...(from ? { from } : {}) } });
    assert.ok(r, "answer " + k);
    const xy = (ps: { x: number; y: number }[]) => ps.map(q => ({ x: q.x, y: q.y }));
    assert.deepEqual(r.quads, xy(prims.flatMap(p => p.k === "circ" && (p as any).sweep !== undefined ? quadrants(p) : [])), "quads " + k);
    assert.deepEqual(r.ints, xy(allIntersections(prims)), "ints " + k);
    assert.deepEqual(r.perp, xy(from ? perpFeet(prims, from) : []), "perp " + k);
    assert.deepEqual(r.tan, xy(from ? tangentPts(prims, from) : []), "tan " + k);
  }
  // unknown command or broken job: null (the window calculates), and the module keeps working
  assert.equal(rustNow("no_such_command", {}), null);
  assert.equal(rustNow("snap_check", { job: { kind: "snap", prims: "x" } }), null);
  assert.ok(rustNow("snap_check", { job: { kind: "snap", prims: [] } }));
});

// The pinned twin cases (the ones `cargo test` runs in the app's Rust) also run in the WebAssembly build: the same answers
// within 1e-9 (like exact_diff in ornament.rs). Missing fields count as null, as in Rust.
const near = (a: unknown, b: unknown, at = ""): string | null => {
  if (typeof a === "number" && typeof b === "number") return Math.abs(a - b) <= 1e-9 * (1 + Math.abs(a)) ? null : `${at}: ${a} vs ${b}`;
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) return `${at}: ${a.length} vs ${b.length} entries`;
    for (let i = 0; i < a.length; i++) { const d = near(a[i], b[i], `${at}[${i}]`); if (d) return d; }
    return null;
  }
  if (a && b && typeof a === "object" && typeof b === "object" && !Array.isArray(a) && !Array.isArray(b)) {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) { const d = near((a as any)[k] ?? null, (b as any)[k] ?? null, `${at}.${k}`); if (d) return d; }
    return null;
  }
  return JSON.stringify(a) === JSON.stringify(b) ? null : `${at}: ${JSON.stringify(a)} vs ${JSON.stringify(b)}`;
};

test("Rust in WebAssembly: the pinned twin cases give the same answers", { skip: !existsSync(file) && "public/wasm/cnc_core.wasm not built" }, async () => {
  const { gunzipSync } = await import("node:zlib");
  assert.ok(await loadRustNow(readFileSync(file)));
  const load = (n: string) => JSON.parse(gunzipSync(readFileSync(new URL(`./fixtures/${n}`, import.meta.url))).toString());
  const bad: string[] = [];
  let n = 0;
  const check = (name: string, cmd: string, args: unknown, want: unknown) => {
    n++;
    const got = rustNow(cmd, args);
    const d = got === null && want !== null ? "no answer" : near(got, want);
    if (d) bad.push(`${name}: ${d}`);
  };
  for (const c of load("snapgeom-cases.json.gz")) check("snap " + n, "snap_check", { job: c.job }, c.want);
  for (const c of load("inputs-cases.json.gz")) check("inputs " + c.name, "inputs_check", { job: c.job }, c.want);
  for (const c of load("editmath-cases.json.gz")) check("editmath " + c.name, "edit_math_check", { job: c.job }, c.want);
  const units = load("units-cases.json.gz") as [unknown[], unknown][];
  check("units", "units_check", { calls: units.map(u => u[0]) }, units.map(u => u[1]));
  for (const c of load("singleline-cases.json.gz")) check("single line " + c.name, "single_line_check", { p: c.p }, c.want);
  for (const c of load("sketchsolve-cases.json.gz")) {
    check("sketch " + c.name, "sketch_solve", { shapes: c.shapes, cons: c.cons, weights: c.weights }, { ok: c.want.ok, shapes: c.want.shapes, iterations: c.want.iterations });
    check("sketch freedom " + c.name, "sketch_freedom", { shapes: c.shapes, cons: c.cons, circles: c.circles }, c.want.free);
  }
  for (const c of load("layercuts-cases.json.gz")) check("layer cuts " + c.name, "layer_cuts_check", { job: c.job }, c.want);
  for (const c of load("cutdata-cases.json.gz")) check("cut data " + c.name, "cut_data_check", { job: c.job }, c.want);
  for (const c of load("places-cases.json.gz")) check("places " + c.name, "places_check", { job: c.job }, c.want);
  for (const c of load("halinfo-cases.json.gz")) check("hal info " + c.name, "hal_info_check", { job: c.job }, c.want);
  const mag = load("magazine-cases.json.gz");
  for (const c of mag.forget) check("magazine forget " + n, "magazine_forget", { prev: c.prev, raw: c.next }, c.want);
  for (const c of load("twosided-cases.json.gz").clean) if (c.want !== null) check("two-sided clean " + n, "two_sided_clean", { raw: c.raw }, c.want);
  const links = load("linkedcopies-cases.json.gz");
  for (const k of ["syncs", "refreshes", "relinks"]) for (const c of links[k]) check(`links ${k} ${n}`, "link_check", { job: c.job }, c.want);
  // polygon-clipping: the same bytes as the app gets (base64 body), the same answers
  for (const c of load("polyclip-cases.json.gz")) {
    if (!c.body) continue; // the orient2d table is not a call
    n++;
    const got = rustNowRaw("polyclip", new Uint8Array(Buffer.from(c.body, "base64")));
    const d = got === null ? "no answer" : near(got, c.want);
    if (d) bad.push(`polyclip ${c.name}: ${d}`);
  }
  assert.ok(n > 900, "cases: " + n);
  assert.deepEqual(bad.slice(0, 10), [], `${bad.length} of ${n} differ`);
});

// Linked copies in the app: syncChecked/refreshChecked take Rust's answer over in place – the same shapes as the window's
// syncLinks/refreshLinks, and the very same objects stay in the list.
test("Rust in WebAssembly: linked copies taken over in place", { skip: !existsSync(file) && "public/wasm/cnc_core.wasm not built" }, async () => {
  const { gunzipSync } = await import("node:zlib");
  assert.ok(await loadRustNow(readFileSync(file)));
  const { syncChecked, refreshChecked } = await import("../src/editor/linkRust.ts");
  const { syncLinks, refreshLinks, shapeIndex } = await import("../src/linkedCopies.ts");
  const links = JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/linkedcopies-cases.json.gz", import.meta.url))).toString());
  const cp = (v: unknown) => JSON.parse(JSON.stringify(v));
  let n = 0;
  for (const c of links.syncs) {
    const a = cp(c.job.shapes), b = cp(c.job.shapes), objs = [...a];
    const ra = syncChecked(a, JSON.stringify(c.job.before), cp(c.job.others));
    const rb = syncLinks(b, cp(c.job.before), cp(c.job.others));
    assert.deepEqual(cp(a), cp(b), "sync shapes " + n);
    assert.deepEqual(ra, rb, "sync result " + n);
    if (a.length === objs.length) assert.ok(a.every((s: unknown, i: number) => s === objs[i]), "same objects " + n);
    n++;
  }
  for (const c of links.refreshes) {
    const la = cp(c.job.lists), lb = cp(c.job.lists);
    const xa = c.job.same >= 0 ? la[c.job.same] : cp(c.job.list), xb = c.job.same >= 0 ? lb[c.job.same] : cp(c.job.list);
    assert.equal(refreshChecked(xa, la), refreshLinks(xb, shapeIndex(lb)), "refresh changed " + n);
    assert.deepEqual(cp(xa), cp(xb), "refresh list " + n);
    n++;
  }
});
