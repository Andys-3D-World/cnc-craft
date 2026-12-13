// REFERENCE OF THE APP for "STL for 3D printing" in the native trial app (native/src/stlexport.rs). Runs the app's own code
// in node with the WebAssembly core: buildSolid (solid_check), shellBounds and stlBinary (src/view3d/solid.ts) for the parts
// partsForRust (src/view3d/solidRust.ts) makes. The grouping (make_groups) and the value texts (build) live in the Rust
// window src-ui/stlh.rs, which cannot run in node; they are written out below line for line (marked "as in …").
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/stl-export-fixtures.ts
// writes native/tests/fixtures/stl-export-twins.json; `cd native && cargo test --release stl_export` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface StlCase extends Case { mode: string; shapes: any[]; layers?: any[]; stored?: any; edits?: { kind?: string; text?: string }[] }

const rect = (x: number, y: number, w: number, h: number, extra: Record<string, unknown> = {}) =>
  ({ id: `r${x}-${y}`, type: "rect", x, y, w, h, rotation: 0, millingMode: "outside", millingDepth: -2, ...extra });
const circle = (x: number, y: number, r: number, extra: Record<string, unknown> = {}) =>
  ({ id: `c${x}-${y}`, type: "circle", x, y, w: r, h: r, rotation: 0, millingMode: "inside", millingDepth: -2, ...extra });
const poly = (pts: number[][], extra: Record<string, unknown> = {}) =>
  ({ id: `p${pts[0][0]}`, type: "polyline", points: pts.map(([x, y]) => ({ x, y })), closed: true, x: 0, y: 0, w: 0, h: 0, rotation: 0, millingMode: "outside", millingDepth: -2, ...extra });
const empty = { format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes: [], machineMode: "mill" };
const plate = [
  rect(0, 0, 120, 80), circle(30, 40, 10), rect(60, 20, 30, 20, { millingMode: "pocket", millingDepth: -1.5 }),
  rect(70, 60, 10, 10, { millingMode: "vcarve", millingDepth: 0 }), rect(5, 5, 4, 4, { millingMode: "on-line" }),
  poly([[100, 10], [115, 10], [108, 30]], { millingMode: "drill", millingDepth: -3 }),
];
const layers = [
  { id: "cut", name: "Cut", color: "#ff0000", mode: "line", power: 90 },
  { id: "eng", name: "Engrave", color: "#00f", mode: "fill", power: 30 },
  { id: "mark", name: "Mark", color: "#00aa00", mode: "line", power: 20 },
];
const c = (name: string, lang: string, mode: string, shapes: any[], o: Partial<StlCase> = {}): StlCase =>
  ({ name, lang, settings: {}, project: empty, mode, shapes, ...o });
const CASES: StlCase[] = [
  c("mill-plate-en", "en", "mill", plate),
  c("mill-raise-de", "de", "mill", plate, { edits: [{}, { kind: "raise", text: "2.5" }, { kind: "recess", text: "abc" }] }),
  c("mill-stored-fr", "fr", "mill", plate, { stored: { groups: { "M:cut": { kind: "body", value: 6 }, "M:pocket": { kind: "skip", value: 0 }, "M:vcarve": { kind: "nope", value: 2 } } } }),
  c("plasma-all-it", "it", "plasma", [rect(0, 0, 60, 60), circle(30, 30, 8)]),
  c("laser-layers-pl", "pl", "laser", [
    rect(0, 0, 100, 60, { laserLayerId: "cut" }), circle(50, 30, 12, { laserLayerId: "cut" }),
    rect(10, 10, 30, 20, { laserLayerId: "eng" }), rect(60, 10, 20, 20, { laserLayerId: "mark" }), rect(10, 40, 10, 10, {}),
  ], { layers }),
  c("mill-nothing-nl", "nl", "mill", [rect(5, 5, 4, 4, { millingMode: "on-line" })], { edits: [{ kind: "skip" }] }),
];

async function runCase(cs: StlCase) {
  const { i18n } = await setupCase(cs);
  const t = i18n.t;
  const S = await import("../../src/view3d/solid.ts");
  const SR = await import("../../src/view3d/solidRust.ts");
  const { isClosedShape } = await import("../../src/shapeTransform.ts") as any;
  // as in def_value / make_groups of stlh.rs (the layer of a shape: its own, else the first – layerForShape without an active one)
  const defValue = (k: string) => ({ body: 3, recess: 0.6, raise: 1, skip: 0 } as any)[k];
  const layerFor = (s: any) => cs.layers ? (cs.layers.find(l => l.id === s.laserLayerId) ?? cs.layers[0] ?? null) : null;
  const millName: Record<string, string> = { "on-line": "mode.engrave", pocket: "mode.pocket", vcarve: "mode.vcarve", drill: "mode.drill" };
  const list: any[] = [];
  for (const s of cs.shapes) {
    if (!isClosedShape(s)) continue;
    let key: string, name: string, color = "#999", kind = "body", value: number = 3;
    if (cs.mode === "plasma") { key = "P"; name = t("stl.all"); }
    else if (cs.mode === "laser") {
      const l = layerFor(s), has = !!l;
      key = `L:${l?.id ? l.id : "-"}`; name = l?.name ? l.name : "–";
      if (l?.color) color = l.color;
      const cut = has && l.mode !== "fill" && Number(l.power) >= 70;
      kind = cut ? "body" : has && l.mode !== "line" ? "recess" : "skip";
      value = defValue(kind);
    } else {
      const m = String(s.millingMode || "outside"), cut = m === "outside" || m === "inside";
      key = `M:${cut ? "cut" : m}`;
      name = cut ? `${t("mode.part")} / ${t("mode.hole")}` : millName[m] ? t(millName[m]) : m;
      kind = cut ? "body" : m === "pocket" || m === "vcarve" || m === "drill" ? "recess" : "skip";
      value = kind === "recess" ? (Math.abs(Number(s.millingDepth)) || 0.6) : defValue(kind);
    }
    const g = list.find(x => x.key === key);
    if (g) g.shapes.push(s); else list.push({ key, name, color, kind, value, shapes: [s] });
  }
  const mem = cs.stored?.groups || {};
  for (const g of list) {
    const m = mem[g.key];
    if (!m) continue;
    const v = Number(m.value);
    if (["body", "recess", "raise", "skip"].includes(m.kind) && Number.isFinite(v) && v >= 0) { g.kind = m.kind; g.value = v; }
  }
  const groups = list.map(g => ({ key: g.key, name: g.name, color: g.color, kind: g.kind, text: String(g.value), n: g.shapes.length }));
  // the window: changed kinds and texts (a new kind proposes its value, as in stl.rs), then build (stlh.rs)
  const texts = list.map(g => String(g.value));
  (cs.edits ?? []).forEach((e, i) => {
    if (!list[i]) return;
    if (e.kind) { list[i].kind = e.kind; texts[i] = String(defValue(e.kind)); }
    if (e.text !== undefined) texts[i] = e.text;
  });
  list.forEach((g, i) => { const v = parseFloat(texts[i]); g.value = Number.isFinite(v) && v >= 0 ? v : defValue(g.kind); });
  const parts = list.filter(g => g.kind !== "skip").map(g => ({ kind: g.kind, value: g.value, shapes: g.shapes }));
  const shells = S.buildSolid(parts as any);
  const b = S.shellBounds(shells);
  let n = 0;
  for (const s of shells) n += s.tris.length / 9;
  const d = (a: number, z: number) => (a - z).toFixed(1);
  const info = b ? t("stl.info", { w: d(b.x1, b.x0), d: d(b.y1, b.y0), h: d(b.z1, b.z0), n }) : t("stl.empty");
  const data = shells.length ? S.stlBinary(shells) : null;
  return { groups, texts, parts: SR.partsForRust(parts as any), info, stl: data && Buffer.from(data).toString("base64") };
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
    console.log(`${cs.name}: ${res.groups.length} groups – ${res.info}`);
    const { project: _p, settings: _s, ...rest } = cs;
    return { ...rest, ...res };
  });
  writeFileSync(new URL("./fixtures/stl-export-twins.json", import.meta.url), JSON.stringify(out) + "\n");
}
