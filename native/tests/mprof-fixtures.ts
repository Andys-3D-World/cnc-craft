// REFERENCE OF THE MATERIAL / MILLING-PROFILE PICKER for the twin test of the native trial app (native/src/mprof.rs).
// The picker lives in src-ui/mprofw.rs (Leptos/WebAssembly, needs the browser) with the host of src/ui/millProfilePicker.ts.
// Each case opens a small project like gcode-fixtures.ts (tools, profiles and materials from the saved settings), then
// does what the picker does, written out below step by step with the app's own helpers: getMillProfiles, MATERIALS,
// materialName, toolForShape, getTool, activeTool, calcCutData, makeCutData, cleanCutData (millProfiles.ts / toolLibrary.ts,
// the values computed by cutdata.rs as WebAssembly), the extra operations (mill_ops) and fmtDia (units.ts).
// After every step: the question (confirm), the list and its value, the text below it and cutData of every shape; at the
// end the G-code (generateGcodeFull) of the shapes, which uses cutData.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/mprof-fixtures.ts
// writes native/tests/fixtures/mprof-twins.json; `cd native && cargo test --release mprof` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

/** a step: select `sel`; `tool` sets the shapes' own tool first; `value` = choice in the list (none: only look);
 * `confirm` = answer to the diameter question */
type Step = { sel: string[]; tool?: string | null; value?: string; confirm?: boolean };
interface PickCase extends Case { steps: Step[] }

const P = 2;
const rect = (id: string, x0: number, y0: number, x1: number, y1: number, extra: Record<string, unknown> = {}) => ({
  id, type: "polyline", points: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(([x, y]) => ({ x: x * P, y: y * P })), closed: true,
  x: x0 * P, y: y0 * P, w: (x1 - x0) * P, h: (y1 - y0) * P, rotation: 0, millingMode: "outside", millingDepth: -3, ...extra,
});
const circle = (id: string, cx: number, cy: number, r: number, extra: Record<string, unknown> = {}) =>
  ({ id, type: "circle", x: cx * P, y: cy * P, w: r * P, h: r * P, rotation: 0, millingMode: "inside", millingDepth: -2, ...extra });
const project = (shapes: unknown[]) => ({ format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes, machineMode: "mill" });
const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, fluteLen: 22, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, rampAngle: 3 },
  { id: "a2", name: "Flat 2 mm", type: "endmill", diameter: 2, shankDia: 3.175, flutes: 2, fluteLen: 8, stepZ: 0.5, feedrate: 600, rpm: 20000, plungeFeed: 200 },
  { id: "a3", name: "V 90°", type: "vbit", diameter: 6, angle: 90, tipDia: 0.1, flutes: 1, stepZ: 1, feedrate: 800, rpm: 18000 },
]);
const profiles = JSON.stringify([
  { id: "mpA", name: "Oak 6", feedrate: 1200, rpm: 18000, stepZ: 1.5, plungeFeed: 300, toolId: "a1", diameter: 6 },
  { id: "mpB", name: "Acrylic", feedrate: 900.5, rpm: 16000, stepZ: 0.8 },
  { id: "mpC", name: "Too fast", feedrate: 9000, rpm: 30000, stepZ: 20, diameter: 2 },
  { id: "bad", name: "", feedrate: -1 },
]);
const materials = JSON.stringify({ edits: { mdf: { vc: 300, fzK: 0.012, fzMax: 0.09, ap: 0.6 } }, custom: [{ id: "cm1", name: "My birch", vc: 250, fzK: 0.01, fzMax: 0.08, ap: 0.5 }] });
const base = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1", cnc_craft_mill_profiles: profiles, cnc_craft_materials: materials };

const CASES: PickCase[] = [
  {
    name: "profiles-and-materials", lang: "en", settings: { ...base, cnc_craft_tool_settings: JSON.stringify({ minRpm: 8000, maxRpm: 24000, maxFeed: 2500, rigid: "normal" }) },
    project: project([
      rect("r1", 20, 20, 80, 60, { toolId: "a1", ops: [{ kind: "chamfer", toolId: "a3", depth: 1 }] }),
      rect("r2", 100, 20, 160, 60),
      circle("c1", 200, 50, 15, { toolId: "a2" }),
    ]),
    steps: [
      { sel: ["r1"] },
      { sel: ["r1"], value: "p:mpA" },
      { sel: ["r1", "c1"], value: "p:mpA", confirm: false },
      { sel: ["r1", "c1"], value: "p:mpA", confirm: true },
      { sel: ["c1"], value: "m:hardwood" },
      { sel: ["r1", "c1"] },
      { sel: ["c1"], value: "p:mpC", confirm: true },
      { sel: ["c1"] },
      { sel: ["r2", "c1"] },
      { sel: ["r1"], value: "" },
      { sel: ["r1", "r2", "c1"], value: "m:cm1" },
      { sel: ["r1", "r2", "c1"], value: "m:mdf" },
      { sel: ["c1"], tool: "a1" },
      { sel: ["r1", "r2", "c1"] },
      { sel: ["r2"], value: "p:mpB" },
      { sel: ["r1", "r2"] },
    ],
  },
  {
    name: "foreign-cut-data-de", lang: "de", settings: { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a2" },
    project: project([
      rect("r1", 20, 20, 80, 60, { toolId: "a1", cutData: { toolId: "a1", d: 6, label: "Alt", src: "p:gone", feedrate: 1000, rpm: 15000, stepZ: 1, plungeFeed: 250 } }),
      rect("r2", 100, 20, 160, 60, { cutData: { toolId: "a2", d: 2, label: "Kaputt", src: "m:softwood", feedrate: -5, rpm: 15000, stepZ: 1 } }),
      circle("c1", 200, 50, 15, { cutData: { toolId: "zz", d: 3, label: "Fremd", src: "m:alu", feedrate: 500, rpm: 12000, stepZ: 0.3 } }),
    ]),
    steps: [
      { sel: ["r1"] },
      { sel: ["r2"] },
      { sel: ["c1"] },
      { sel: ["r1", "r2", "c1"] },
      { sel: ["c1"], value: "m:alu" },
      { sel: ["r1", "c1"], value: "m:steel" },
      { sel: ["r1"], value: "p:none" },
    ],
  },
  {
    name: "diameter-question-fr", lang: "fr", settings: { ...base, cnc_craft_active_tool_id: "a2" },
    project: project([rect("r1", 20, 20, 80, 60), rect("r2", 100, 20, 160, 60, { toolId: "a3" }), circle("c1", 200, 50, 15, { toolId: "a1" })]),
    steps: [
      { sel: ["r1", "r2", "c1"], value: "p:mpA", confirm: false },
      { sel: ["r1", "r2", "c1"], value: "p:mpC", confirm: false },
      { sel: ["r1", "r2", "c1"], value: "p:mpC", confirm: true },
      { sel: ["r2"], value: "m:foam" },
      { sel: ["r1", "c1"], value: "p:mpB" },
      { sel: ["r1", "r2", "c1"] },
    ],
  },
];

async function runCase(c: PickCase) {
  const { shapes, cam } = await setupCase(c);
  const TL = await import("../../src/toolLibrary.ts");
  const MP = await import("../../src/millProfiles.ts");
  const { rustOnly } = await import("../../src/wasm/rustNow.ts");
  const { fmtDia } = await import("../../src/units.ts");
  const i18n = await import("../../src/i18n/i18n.ts");
  const t = i18n.t;
  const MIXED = "__mixed__", OTHER = "__other__";
  const toolForShape = (s: any) => TL.toolForShape(s);
  const clean = (x: any) => MP.cleanCutData(x);
  const extraOps = (s: any): any[] => rustOnly("mill_ops", { ops: s?.ops ?? null }, "mill ops");
  const fits = (cd: any, tool: any) => !!tool && cd.toolId === tool.id && Math.abs(Number(cd.d) - Number(tool.diameter)) < 1e-3;
  const profileFits = (p: any, d: any) => !p.diameter || Math.abs(Number(p.diameter) - Number(d)) < 1e-3;
  const key = (sel: any[]) => sel.map(s => String(s.id)).join(",");
  let limitedFor = "";

  // status_text in mprofw.rs
  const statusText = (sel: any[]) => {
    const parts: string[] = [];
    const data = sel.map(s => [s, clean(s.cutData), toolForShape(s)] as const);
    const off = data.filter(([, cd, tool]) => cd && !fits(cd, tool)).length;
    const on = data.filter(([, cd, tool]) => cd && fits(cd, tool));
    if (off > 0) parts.push(t("mprof.off", { n: off }));
    if (on.length) {
      const sigs = new Set(on.map(([, cd]) => ["feedrate", "rpm", "stepZ", "plungeFeed"].map(k => String((cd as any)[k])).join("|")));
      if (sigs.size === 1) {
        const cd: any = on[0][1];
        parts.push(t("mprof.values", { f: cd.feedrate, s: cd.rpm, z: cd.stepZ, p: cd.plungeFeed ?? 0 }));
      } else parts.push(t("mprof.valuesMixed"));
      if (on.length < sel.length - off) parts.push(t("mprof.partly", { n: on.length, all: sel.length }));
      parts.push(t("mprof.toolKept"));
    }
    if (sel.length > 0 && limitedFor === key(sel)) parts.push(t("mprof.limited"));
    const active = TL.activeTool;
    let otherOps = 0;
    for (const [s, cd] of on) for (const o of extraOps(s)) {
      const tl: any = TL.getTool(o.toolId) || active;
      if (tl?.id !== (cd as any).toolId) otherOps++;
    }
    if (otherOps > 0) parts.push(t("mprof.opsOwn", { n: otherOps }));
    return parts.join(" ");
  };
  // refresh in mprofw.rs: list and its value
  const list = (sel: any[]) => {
    const profiles = MP.getMillProfiles(), mats = TL.MATERIALS;
    const srcs = new Set(sel.map(s => clean(s.cutData)?.src || ""));
    const only = srcs.size === 1 ? [...srcs][0] : MIXED;
    const known = !only || only === MIXED || (only.startsWith("p:") && profiles.some(p => "p:" + p.id === only))
      || (only.startsWith("m:") && mats.some(m => "m:" + m.id === only));
    const first = sel.find(s => s.cutData);
    const label = clean(first?.cutData)?.label || "?";
    const opts: { value: string; label: string; disabled: boolean; group: string | null }[] = [];
    if (only === MIXED) opts.push({ value: MIXED, label: t("tool.mixed"), disabled: true, group: null });
    if (!known) opts.push({ value: OTHER, label, disabled: true, group: null });
    opts.push({ value: "", label: t("mprof.useTool"), disabled: false, group: null });
    for (const p of profiles) opts.push({ value: "p:" + p.id, label: p.name + (p.diameter ? " · " + fmtDia(p.diameter) : ""), disabled: false, group: t("mprof.own") });
    for (const m of mats) opts.push({ value: "m:" + m.id, label: TL.materialName(m.id), disabled: false, group: t("mprof.builtin") });
    return { value: known ? only : OTHER, opts };
  };
  // apply_choice in mprofw.rs; returns the question when there was one
  const apply = (sel: any[], value: string, answer: boolean | undefined): string | null => {
    if (!sel.length || value === MIXED || value === OTHER) return null;
    if (!value) { for (const s of sel) delete s.cutData; return null; }
    const isProfile = value.startsWith("p:"), rest = value.slice(2);
    const profile = isProfile ? MP.getMillProfiles().find(p => p.id === rest) : undefined;
    const matId = value.startsWith("m:") ? rest : "";
    if (isProfile && !profile) return null;
    if (!isProfile && !TL.MATERIALS.some(m => m.id === matId)) return null;
    let asked: string | null = null;
    if (profile) {
      const other = new Set<number>();
      for (const s of sel) { const d = toolForShape(s)?.diameter; if (d && !profileFits(profile, d)) other.add(d); }
      if (other.size) {
        asked = t("mprof.diaConfirm", { name: profile.name, pd: profile.diameter ?? 0, d: [...other].join(", ") });
        if (!answer) return asked;
      }
    }
    for (const s of sel) {
      const tool: any = toolForShape(s);
      if (!tool) continue;
      const [v, label] = profile ? [profile, profile.name] : [TL.calcCutData(tool, matId, TL.toolSettings), TL.materialName(matId)];
      const cd: any = MP.makeCutData(tool, v as any, label, value, TL.toolSettings);
      const data = { ...cd };
      delete data.limited;
      if (cd.limited) limitedFor = key(sel);
      s.cutData = data;
    }
    return asked;
  };

  const out: unknown[] = [];
  for (const st of c.steps) {
    const sel = shapes.filter((s: any) => st.sel.includes(s.id));
    if (st.tool !== undefined) for (const s of sel) { if (st.tool) s.toolId = st.tool; else delete s.toolId; }
    let ask: string | null = null;
    if (st.value !== undefined) {
      limitedFor = "";
      ask = apply(sel, st.value, st.confirm);
    }
    const l = list(sel);
    out.push({ ask, value: l.value, opts: l.opts, status: statusText(sel), cut: shapes.map((s: any) => s.cutData ?? null) });
  }
  (await import("../../src/main.ts") as any).state.shapes = shapes;
  const made = await cam.generateGcodeFull(shapes);
  return { out, gcode: made.gcode, warnings: made.warnings };
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (at >= 0) {
  process.stdout.write("\u0001" + JSON.stringify(await runCase(CASES[Number(process.argv[at + 1])])));
} else if (main) {
  const res = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const x = JSON.parse(body);
    console.log(`${c.name}: ${x.out.length} steps, ${x.gcode ? x.gcode.split("\n").length + " lines" : "no G-code"}`);
    return { ...c, ...x };
  });
  writeFileSync(new URL("./fixtures/mprof-twins.json", import.meta.url), JSON.stringify(res, null, 1) + "\n");
}
