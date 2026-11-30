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
  for (const c of load("genrun-cases.json.gz")) check("generator run " + c.name, "gen_run_check", { job: c.job }, c.want);
  for (const c of load("gcodelint-cases.json.gz")) check("g-code check " + (c.name ?? n), "gcode_lint_check", { job: c.job }, c.want);
  for (const c of load("twosided-cases.json.gz").jobs) check("two-sided " + (c.name ?? n), "two_sided", { job: c.job }, c.want);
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
  // small rules and jog planning (Stop, spindle, WCS, gamepad, hold to jog) – the same pairs `cargo test` replays
  for (const f of ["rules", "jogrules"]) {
    const pairs = load(`${f}-cases.json.gz`) as [unknown[], unknown][];
    n += pairs.length - 1;
    check(f, f === "rules" ? "rules_check" : "jog_rules_check", { calls: pairs.map(p => p[0]) }, pairs.map(p => p[1]));
  }
  // X/Y probing (replayed with the recorded machine answers), camera offset, height map
  const xy = load("xyprobe-cases.json.gz");
  for (const c of xy.cases) check("xy probe " + c.name, "xy_probe_check", { job: c.job, log: c.log }, c.want);
  for (const c of xy.cleans) check("xy clean " + n, "xy_probe_check", { job: { kind: "clean", o: c.o } }, c.want);
  for (const c of xy.sides) check("xy sides " + n, "xy_probe_check", { job: { kind: "sides", s: c.s } }, c.want);
  for (const c of xy.zeros) if (c.want !== null) check("xy zero " + n, "xy_probe_check", { job: { kind: "zero", pos: c.pos, found: c.found, val: c.val } }, c.want);
  const cams = load("cameraoffset-cases.json.gz") as [unknown[], unknown][];
  n += cams.length - 1;
  check("camera offset", "camera_offset_check", { calls: cams.map(p => p[0]) }, cams.map(p => p[1]));
  for (const c of load("heightmap-cases.json.gz")) check("height map " + c.name, "height_map_check", { job: c.job }, c.want);
  for (const c of load("calcops-cases.json.gz")) check("calc " + c.name, "calc_check", { job: c.job }, c.want);
  for (const c of load("pathops-cases.json.gz")) check("path op " + c.name, "path_op_check", { job: c.job }, c.want);
  for (const c of load("jobresume-cases.json.gz")) check("job resume " + c.name, "job_resume_check", { job: c.job }, c.want);
  // node graph: the summaries per node and "place on bed" (finished shapes per output node)
  for (const c of load("nodegraph-cases.json.gz")) check("node graph " + c.name, "node_graph_check", { job: c.job }, c.want);
  for (const c of load("nodegraph-place.json.gz")) check("node place " + c.name, "node_graph_place", { job: c.job }, c.want);
  {
    const svg = JSON.parse(readFileSync(new URL("./fixtures/importsvg-cases.json", import.meta.url), "utf8"));
    check("svg paths", "import_svg", svg.job, svg.want);
    const { subsOk } = await import("../src/importers/svgSubs.ts");
    const r = rustNow<any>("import_svg", svg.job);
    assert.ok(r && r.paths.every(subsOk), "every SVG path answer passes subsOk");
  }
  assert.ok(n > 900, "cases: " + n);
  assert.deepEqual(bad.slice(0, 10), [], `${bad.length} of ${n} differ`);
});

// Linked copies in the app: syncChecked/refreshChecked take Rust's answer over in place – the same shapes as the window's
// syncLinks/refreshLinks, and the very same objects stay in the list.
test("Rust in WebAssembly: linked copies taken over in place", { skip: !existsSync(file) && "public/wasm/cnc_core.wasm not built" }, async () => {
  const { gunzipSync } = await import("node:zlib");
  assert.ok(await loadRustNow(readFileSync(file)));
  const { syncChecked, refreshChecked, cleanChecked } = await import("../src/editor/linkRust.ts");
  const { syncLinks, refreshLinks, shapeIndex, cleanLinks } = await import("../src/linkedCopies.ts");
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
  // the pinned list (with null entries – the window cleans that one) and the same list with shapes only (Rust cleans it)
  const shapesOnly = links.clean.job.list.filter((x: unknown) => x && typeof x === "object");
  assert.ok(Array.isArray(rustNow("link_check", { job: { kind: "clean", list: shapesOnly } })), "Rust cleans a list of shapes");
  for (const list of [links.clean.job.list, shapesOnly]) {
    const a = cp(list), b = cp(list), objs = [...a];
    cleanChecked(a); cleanLinks(b);
    assert.deepEqual(cp(a), cp(b), "clean " + n);
    if (a.length === objs.length) assert.ok(a.every((s: unknown, i: number) => s === objs[i]), "clean: same objects " + n);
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

// Jog planning from Rust only reaches the machine after these checks (src/jogRulesRust.ts). Every pinned answer must
// pass – otherwise the window would quietly plan everything itself – and a tampered answer must fail.
test("jog checks: Rust's pinned answers pass, tampered ones fail", async () => {
  const { gunzipSync } = await import("node:zlib");
  const j = await import("../src/jogRulesRust.ts");
  const { ACTIONS } = await import("../src/gamepadLogic.ts");
  const pairs = JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/jogrules-cases.json.gz", import.meta.url))).toString()) as [any[], any][];
  const cp = (v: unknown) => JSON.parse(JSON.stringify(v));
  const okOf: Record<string, (a: any[], r: any) => boolean> = {
    velocity: (a, r) => j.velOk(r, a[0], a[1]),
    limitToMachine: (a, r) => j.capOk(r, a[0], a[1]),
    holdVelocity: (a, r) => j.holdVelOk(r, a[0], a[1], a[2]),
    aheadMs: (_a, r) => j.aheadOk(r),
    planStep: (a, r) => j.padStepOk(r, a[0], a[1], a[2]),
    planHoldStep: (a, r) => j.holdStepOk(r, a[0], a[1], a[2], a[3]),
    normalizeConfig: (_a, r) => j.cfgOk(r),
    assignButton: (_a, r) => j.cfgOk(r),
    normalizePrefs: (_a, r) => j.prefsOk(r),
    setLevelFeed: (_a, r) => j.prefsOk(r),
  };
  let n = 0, steps = 0;
  for (const [[name, ...args], want] of pairs) {
    const ok = okOf[name];
    if (!ok || (name === "planStep" && args.length > 3) || (name === "planHoldStep" && args.length > 4)) continue;
    // the app always plans with three axes; shorter vectors are edge cases for the twin
    const v3 = (x: unknown) => Array.isArray(x) && x.length === 3;
    if (["velocity", "limitToMachine", "holdVelocity", "aheadMs", "planStep", "planHoldStep"].includes(name) &&
      !(v3(args[0]) && (!name.startsWith("plan") || v3(args[1])))) continue;
    // NaN in the window's answer (a stick with two values) comes as null: the check rightly sends that to the window
    if (/null/.test(JSON.stringify(want))) continue;
    // the panel only assigns known targets on a checked config; odd targets are there for the twin, not the app
    if (name === "assignButton" && (!j.cfgOk(args[0]) || ![...ACTIONS, "deadman"].includes(args[1]))) continue;
    if (name === "setLevelFeed" && !j.prefsOk(args[0])) continue;
    n++;
    assert.ok(ok(args, cp(want)), `${name} ${JSON.stringify(args)} → ${JSON.stringify(want)} rejected`);
    if ((name === "planStep" || name === "planHoldStep") && want.line) {
      steps++;
      const i = want.delta.findIndex((d: number) => d !== 0);
      const far = cp(want); far.delta[i] *= 2; far.end[i] += want.delta[i];
      far.line = far.line.replace(/([XYZ])(-?\d+\.\d{3})/, (_m: string, ax: string, v: string) => ax === "XYZ"[i] ? ax + (2 * +v).toFixed(3) : _m);
      assert.ok(!ok(args, far), `${name}: twice as far must fail`);
      const back = cp(want); back.delta[i] = -back.delta[i]; back.end[i] = args[1][i] + back.delta[i];
      assert.ok(!ok(args, back), `${name}: the other way must fail`);
      assert.ok(!ok(args, { ...cp(want), line: want.line + "\nG0 X0" }), `${name}: a second line must fail`);
      assert.ok(!ok(args, { ...cp(want), feed: want.feed * 3, line: want.line.replace(/F\d+$/, "F" + want.feed * 3) }), `${name}: faster must fail`);
    }
  }
  assert.ok(n >= 150 && steps >= 20, `checked ${n}, steps ${steps}`);
  // speeds over the machine limit, a button used twice, a feed out of range
  assert.ok(!j.capOk([3000, 0, 0], [3000, 0, 0], [2000, undefined, undefined]));
  assert.ok(!j.holdVelOk([0, 0, 900], [0, 0, 1], 1000, [undefined, undefined, undefined]), "Z without $112 at most 600");
  const cfg = cp(pairs.find(p => p[0][0] === "normalizeConfig")![1]);
  assert.ok(j.cfgOk(cfg));
  assert.ok(!j.cfgOk({ ...cfg, buttons: { ...cfg.buttons, stop: cfg.deadman } }), "deadman button used twice");
  assert.ok(!j.prefsOk({ hold: false, level: "fast", feeds: { slow: 200, medium: 1000, fast: 99999 } }));
});

// sureNow: Rust's answer only when it is exactly the window's; otherwise the window's (machine commands, plans)
test("sureNow: Rust only when equal, else the window", { skip: !existsSync(file) && "public/wasm/cnc_core.wasm not built" }, async () => {
  assert.ok(await loadRustNow(readFileSync(file)));
  const { sureNow, sameJson } = await import("../src/wasm/rustNow.ts");
  const job = { job: { kind: "zero", pos: { x: 94, y: 44 }, found: { x: 100, y: 50 }, val: { x: 0, y: 0 } } };
  assert.equal(sureNow("xy_probe_check", job, () => "G10 L20 P0 X-6.000 Y-6.000"), "G10 L20 P0 X-6.000 Y-6.000");
  const warn = console.warn;
  let warned = 0;
  console.warn = () => { warned++; };
  try {
    assert.equal(sureNow("xy_probe_check", job, () => "G10 L20 P0 X0.000 Y0.000", "zero test"), "G10 L20 P0 X0.000 Y0.000", "the window wins");
    assert.equal(sureNow("no_such_command", {}, () => 5), 5, "no Rust answer: the window");
  } finally { console.warn = warn; }
  assert.ok(warned >= 1);
  assert.ok(sameJson({ a: 1, b: [1, undefined] }, { b: [1, null], a: 1, c: undefined }));
  assert.ok(!sameJson({ a: 1 }, { a: 2 }));
});

// grblHAL settings: after reading $EG/$ES/$ESG the settings come from Rust – the same as the pinned reading
test("halInfoNow: Rust's reading of the settings replaces the window's", { skip: !existsSync(file) && "public/wasm/cnc_core.wasm not built" }, async () => {
  const { gunzipSync } = await import("node:zlib");
  assert.ok(await loadRustNow(readFileSync(file)));
  const { halInfoNow } = await import("../src/halinfoRust.ts");
  const { hal } = await import("../src/grblhalInfo.ts");
  const cases = JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/halinfo-cases.json.gz", import.meta.url))).toString());
  let n = 0;
  for (const c of cases) {
    const rec: [string, boolean][] = c.job.lines.map((l: string, i: number) => [l, c.want.handled[i]]);
    hal.settings.clear(); hal.groups.clear();
    assert.ok(halInfoNow(rec), "taken " + c.name);
    assert.deepEqual(JSON.parse(JSON.stringify([...hal.settings.values()])), c.want.settings, c.name);
    assert.deepEqual([...hal.groups.entries()], c.want.groups, c.name);
    // the window saw other lines as settings lines: Rust's reading is not used
    if (rec.length) {
      hal.settings.clear();
      const odd = rec.map(([l, h], i) => [l, i === 0 ? !h : h] as [string, boolean]);
      const warn = console.warn; console.warn = () => {};
      try { assert.ok(!halInfoNow(odd), "refused " + c.name); } finally { console.warn = warn; }
      assert.equal(hal.settings.size, 0);
    }
    n++;
  }
  assert.ok(n >= 5, "cases " + n);
});

// joinChains from Rust: every pinned answer passes chainsOk, a shape used twice or an unknown one does not
test("chainsOk: Rust's joinChains answers pass, broken ones fail", async () => {
  const { gunzipSync } = await import("node:zlib");
  const { chainsOk } = await import("../src/editor/pathOpsRust.ts");
  const cases = JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/pathops-cases.json.gz", import.meta.url))).toString());
  let n = 0;
  for (const c of cases) {
    if (c.job.op !== "joinChains") continue;
    n++;
    assert.ok(chainsOk(c.want, c.job.items.length), c.name);
    const used = c.want.closed[0]?.from[0] ?? c.want.left[0]?.from[0];
    if (used === undefined) continue;
    assert.ok(!chainsOk({ ...c.want, left: [...c.want.left, { from: [used], gap: 1 }] }, c.job.items.length), "twice " + c.name);
    assert.ok(!chainsOk({ ...c.want, left: [...c.want.left, { from: [c.job.items.length], gap: 1 }] }, c.job.items.length), "unknown " + c.name);
  }
  assert.ok(n >= 3, "joinChains cases " + n);
});

// Generators: tagNow writes Rust's tags into the very same shapes; checkRunNow gives the window's check
test("generator runs: tagged and checked by Rust in place", { skip: !existsSync(file) && "public/wasm/cnc_core.wasm not built" }, async () => {
  const { gunzipSync } = await import("node:zlib");
  assert.ok(await loadRustNow(readFileSync(file)));
  const { tagNow, checkRunNow } = await import("../src/editor/genRunRust.ts");
  const cases = JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/genrun-cases.json.gz", import.meta.url))).toString());
  let tags = 0, checks = 0;
  for (const c of cases) {
    if (c.job.op === "tag" && c.want.id) {
      const made = JSON.parse(JSON.stringify(c.job.made)), objs = [...made];
      let window = false;
      const id = tagNow(made, c.job.type, c.job.settings, () => { window = true; return null; });
      assert.ok(!window && typeof id === "string", "from Rust " + c.name);
      assert.ok(made.every((s: unknown, i: number) => s === objs[i]), "same objects " + c.name);
      // the same as the pinned tags, with this run's id
      assert.deepEqual(made, JSON.parse(JSON.stringify(c.want.made).split(JSON.stringify(c.want.id)).join(JSON.stringify(id))), c.name);
      tags++;
    }
    if (c.job.op === "check") {
      let window = 0;
      const got = checkRunNow(c.job.parts, () => { window++; return c.want; });
      assert.deepEqual(got, c.want, c.name);
      assert.equal(window, 1, "the window checks too " + c.name);
      checks++;
    }
  }
  assert.ok(tags >= 3 && checks >= 5, `${tags} tags, ${checks} checks`);
});
