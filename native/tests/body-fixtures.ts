// REFERENCE OF THE APP for the window "3D body" (extrude) in the native trial app (native/src/bodywin.rs). Runs the app's
// own code in node with the WebAssembly core: regionOf, shellBounds and stlBinary (src/view3d/solid.ts), bodyShells, volume,
// topOf and millPlan (src/editor/body3d.ts), isClosedShape and createPolyline (src/shapeTransform.ts). The flow of the window
// (steps, rows, fields, edges, delete, milling shapes) lives in the Rust window src-ui/bodyh.rs, which cannot run in node;
// it is written out below line for line (marked "as in …"). New ids are random in the app: here they are counted (n1, n2 …)
// and the native test counts the same way.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/body-fixtures.ts
// writes native/tests/fixtures/body-twins.json; `cd native && cargo test --release body` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

type Step = { add?: string[]; num?: [number, string, string]; edge?: [number, string, string]; on?: [number, boolean]; op?: [number, string]; del?: number; mill?: boolean };
interface BodyCase extends Case { shapes: any[]; thick: number; tools: any[]; steps: Step[] }

const rect = (id: string, x: number, y: number, w: number, h: number, extra: Record<string, unknown> = {}) =>
  ({ id, type: "rect", x: x * 2, y: y * 2, w: w * 2, h: h * 2, rotation: 0, millingMode: "outside", millingDepth: -2, ...extra });
const circle = (id: string, x: number, y: number, r: number, extra: Record<string, unknown> = {}) =>
  ({ id, type: "circle", x: x * 2, y: y * 2, w: r * 2, h: r * 2, rotation: 0, millingMode: "inside", millingDepth: -2, ...extra });
const line = (id: string) => ({ id, type: "line", x: 0, y: 0, w: 20, h: 0, rotation: 0, x1: 0, y1: 0, x2: 20, y2: 0, millingMode: "on-line", millingDepth: -1 });
const empty = { format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes: [], machineMode: "mill" };
const vbit = { id: "v1", name: "V-bit 90°", type: "vbit", diameter: 6, angle: 90, flutes: 2, stepZ: 1, feedrate: 800, rpm: 18000 };
const flat = { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000 };
const plate = [rect("plate", 10, 10, 100, 60), circle("hole", 30, 40, 8), rect("pocket", 60, 25, 30, 20), circle("boss", 75, 35, 5), line("ln")];
const c = (name: string, lang: string, steps: Step[], o: Partial<BodyCase> = {}): BodyCase =>
  ({ name, lang, settings: {}, project: empty, shapes: plate, thick: 12, tools: [flat, vbit], steps, ...o });
const CASES: BodyCase[] = [
  c("body-plate-en", "en", [{ add: ["plate", "hole"] }]),
  c("body-pocket-mill-de", "de", [{ add: ["plate", "hole"] }, { add: ["pocket"] }, { add: ["boss"] }, { op: [2, "join"] }, { num: [2, "h", "3,5"] }, { mill: true }]),
  c("body-edges-fr", "fr", [{ add: ["plate", "hole", "ln"] }, { add: ["pocket"] }, { edge: [1, "chamfer", "1,5"] }, { edge: [0, "round", "abc"] }, { num: [1, "z0", "x"] },
    { num: [1, "h", "0"] }, { mill: true }]),
  c("body-no-vbit-it", "it", [{ add: ["plate"] }, { add: ["pocket"] }, { edge: [1, "chamfer", "2"] }, { mill: true }], { tools: [flat], thick: 0 }),
  c("body-off-del-nl", "nl", [{ add: ["plate", "hole"] }, { add: ["pocket"] }, { add: ["boss"] }, { on: [1, false] }, { del: 0 }, { num: [0, "z0", "-4"] }]),
  c("body-missing-pl", "pl", [{ add: ["ln"] }, { add: ["plate"] }, { add: ["pocket"] }], { shapes: plate.filter(s => s.id !== "boss") }),
  c("body-down-es", "es", [{ add: ["plate"] }, { num: [0, "h", "-6"] }, { add: ["hole", "boss"] }, { mill: true }], { thick: 6 }),
];

async function runCase(cs: BodyCase) {
  const { i18n } = await setupCase(cs);
  const t = i18n.t;
  const S = await import("../../src/view3d/solid.ts");
  const B = await import("../../src/editor/body3d.ts");
  const ST = await import("../../src/shapeTransform.ts") as any;
  let next = 0;
  const nid = () => `n${++next}`;
  const app = { shapes: JSON.parse(JSON.stringify(cs.shapes)) as any[], selectedShapeIds: [] as string[] };
  const log: string[] = [];
  const byId = () => new Map(app.shapes.map(s => [s.id, s]));
  // as in all_features / active / eval_feat / z_range of bodyh.rs
  const allFeatures = () => {
    const out: { f: any; owner: any }[] = [];
    for (const x of app.shapes) if (x.feat3d) for (const f of x.feat3d) out.push({ f, owner: x });
    return out.sort((a, b) => a.f.seq - b.f.seq);
  };
  const active = (all: { f: any }[]) => all.filter(e => !e.f.off);
  const zRange = (z0: number, h: number) => (h >= 0 ? [z0, z0 + h] : [z0 + h, z0]);
  const evalFeat = (f: any, by: Map<string, any>) => {
    const sh = f.profile.map((id: string) => by.get(id)).filter((x: any) => x && ST.isClosedShape(x));
    const [z0, z1] = zRange(Number(f.z0), Number(f.h));
    const edge = f.edge && Number(f.edge.size) > 0 ? f.edge : undefined;
    return { op: f.op, z0, z1, region: sh.length ? S.regionOf(sh) : [], missing: f.profile.length - sh.length, edge };
  };
  const evalAll = (list: { f: any }[]) => { const by = byId(); return list.map(e => evalFeat(e.f, by)); };
  // as in add_from_selection
  const addFromSelection = (ids: string[]) => {
    const sel = app.shapes.filter(x => ids.includes(x.id) && ST.isClosedShape(x));
    if (!sel.length) { log.push(t("body.selectClosed")); return false; }
    const all = allFeatures();
    const top = B.topOf(evalAll(active(all)) as any);
    const thick = cs.thick > 0 ? cs.thick : 10;
    const join = !(all.length > 0 && top > 0);
    const seq = all.length ? Math.max(...all.map(e => e.f.seq)) : 0;
    const f = { id: `f-${nid()}`, seq: seq + 1, op: join ? "join" : "cut", z0: join ? 0 : top, h: join ? thick : -Math.min(5, top), profile: sel.map(x => x.id) };
    sel[0].feat3d = [...(sel[0].feat3d ?? []), f];
    log.push(t(join ? "body.addedJoin" : "body.addedCut", { n: sel.length }));
    return true;
  };
  // as in release_sketch
  const releaseSketch = () => {
    const used = new Set<any>();
    for (const e of allFeatures()) { const p = e.f.profile; if (Array.isArray(p)) for (const id of p) used.add(id); else used.add(p); }
    for (const x of app.shapes) if (x.noMill && !used.has(x.id)) delete x.noMill;
  };
  // as in make_mill_shapes
  const makeMillShapes = () => {
    const entries = active(allFeatures());
    const plan = B.millPlan(evalAll(entries) as any);
    if (!plan.ops.length) { log.push(t("body.millNone")); return; }
    const gid = `grp-3d-${nid()}`;
    const vb = cs.tools.find(tl => ["vbit", "chamfer", "countersink", "drill", "spotdrill"].includes(tl.type) && tl.angle > 0 && tl.angle < 180 && tl.type !== "drill" && tl.type !== "spotdrill");
    const made = plan.ops.map((o: any) => {
      const ring = o.ring.map((p: number[]) => ({ x: p[0] * 2, y: p[1] * 2 }));
      const extra: any = o.mode === "chamfer"
        ? { groupId: gid, millingDepth: -(+(o.width || 1).toFixed(4)), from3d: true, chamferW: o.width, chamferSide: o.side, ...(vb ? { toolId: vb.id } : {}) }
        : { groupId: gid, millingDepth: -(+o.depth.toFixed(4)), from3d: true };
      const s = ST.createPolyline(ring, true, o.mode, extra);
      s.id = nid();
      return s;
    });
    const byKey = new Map<string, string>();
    plan.ops.forEach((o: any, i: number) => { if (o.key) byKey.set(o.key, made[i].id); });
    plan.ops.forEach((o: any, i: number) => { if (o.islandOf && byKey.has(o.islandOf)) made[i].islandFor = [byKey.get(o.islandOf)]; });
    const sketch = new Set<string>();
    for (const e of entries) for (const id of e.f.profile) sketch.add(id);
    app.shapes = [...app.shapes.filter(x => !x.from3d), ...made];
    for (const x of app.shapes) if (sketch.has(x.id)) x.noMill = true;
    app.selectedShapeIds = made.map((x: any) => x.id);
    const thick = Number.isNaN(cs.thick) ? 0 : cs.thick;
    const h = +plan.height.toFixed(2);
    log.push(t("body.millDone", { n: made.length, h }));
    if (thick > 0 && Math.abs(thick - plan.height) > 0.01) log.push(t("body.millThick", { h, t: thick }));
    if (plan.inner) log.push(t("body.millInner", { n: plan.inner }));
    if (plan.raised) log.push(t("body.millRaisedOk", { n: plan.raised }));
    const chamfers = plan.ops.filter((o: any) => o.mode === "chamfer").length;
    if (chamfers) log.push(t(vb ? "body.millChamfer" : "body.millChamferNoTool", { n: chamfers, tool: vb?.name || "" }));
    if (plan.rounds) log.push(t("body.millRounds", { n: plan.rounds }));
    if (plan.edgeLow) log.push(t("body.millEdgeLow", { n: plan.edgeLow }));
  };
  // as in list(): the rows of the window
  const fx = (v: number, n: number) => String(+Number(v).toFixed(n));
  const rows = () => {
    const by = byId();
    return allFeatures().map(e => {
      const f = e.f, ev = evalFeat(f, by);
      let hint = t("body.profile", { n: f.profile.length - ev.missing });
      if (ev.missing) hint += ` · ⚠ ${t("body.missing", { n: ev.missing })}`;
      if (!ev.region.length) hint += ` · ⚠ ${t("body.noArea")}`;
      return { on: !f.off, op: f.op, z0: fx(f.z0, 3), h: fx(f.h, 3), edge: f.edge?.kind || "", esize: fx(f.edge?.size || 1, 3), hint };
    });
  };
  const pf = (s: string) => parseFloat(s.replace(",", "."));
  for (const st of cs.steps) {
    const ent = allFeatures();
    if (st.add) addFromSelection(st.add);
    if (st.num) { const [i, key, text] = st.num, v = pf(text), f = ent[i]?.f; if (f && Number.isFinite(v) && (key !== "h" || v !== 0)) f[key] = v; }
    if (st.edge) {
      const [i, kind, size] = st.edge, f = ent[i]?.f, v = pf(size);
      if (f) { if (!kind) delete f.edge; else f.edge = { kind, size: Number.isFinite(v) && v > 0 ? v : 1 }; }
    }
    if (st.on) { const f = ent[st.on[0]]?.f; if (f) { if (st.on[1]) delete f.off; else f.off = true; } }
    if (st.op) { const f = ent[st.op[0]]?.f; if (f) f.op = st.op[1]; }
    if (st.del !== undefined) {
      const e = ent[st.del];
      if (e) {
        e.owner.feat3d = e.owner.feat3d.filter((y: any) => y !== e.f);
        if (!e.owner.feat3d.length) delete e.owner.feat3d;
        releaseSketch();
      }
    }
    if (st.mill) makeMillShapes();
  }
  // as in rebuild(): body, size and volume
  const feats = evalAll(active(allFeatures()));
  const shells = B.bodyShells(feats as any);
  const b = S.shellBounds(shells);
  const v = B.volume(feats as any);
  const d = (a: number, z: number) => (a - z).toFixed(1);
  const info = b ? t("body.info", { w: d(b.x1, b.x0), d: d(b.y1, b.y0), h: d(b.z1, b.z0), v: (v / 1000).toFixed(1) }) : t("body.empty");
  const stl = shells.length ? Buffer.from(S.stlBinary(shells)).toString("base64") : null;
  return { out: app.shapes, sel: app.selectedShapeIds, rows: rows(), log, info, stl };
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (at >= 0) {
  process.stdout.write("\u0001" + JSON.stringify(await runCase(CASES[Number(process.argv[at + 1])])));
} else if (main) {
  const out = CASES.map((cs, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${cs.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${cs.name}: ${res.rows.length} steps – ${res.info}`);
    const { project: _p, settings: _s, ...rest } = cs;
    return { ...rest, ...res };
  });
  writeFileSync(new URL("./fixtures/body-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
