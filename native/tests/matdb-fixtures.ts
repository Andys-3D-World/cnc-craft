// REFERENCE OF THE MATERIAL DATABASE WINDOW for the twin test of the native trial app (native/src/matdbwin.rs).
// The window lives in src-ui/matdb.rs (Leptos/WebAssembly, needs the browser); its rows and changes are in src-ui/matdbh.rs,
// which calls the app's own helpers: setMaterial, resetMaterial, addMaterial, removeMaterial, materialEdited, calcCutData
// (toolLibrary.ts) and addMillProfile, updateMillProfile, removeMillProfile (millProfiles.ts). Below, every step does what
// matdbh.rs does for one input, with those helpers (values computed by cutdata.rs as WebAssembly). After every step: the
// material list, the saved state (cnc_craft_materials, cnc_craft_mill_profiles), the profile list, which built-in
// materials count as edited, the example column and calcCutData of a few tools in every material.
// New ids come from Date.now/Math.random: both are fixed here, the ids are written to the fixture for the native side.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/matdb-fixtures.ts
// writes native/tests/fixtures/matdb-twins.json; `cd native && cargo test --release matdb` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

type Step =
  | { op: "setMat"; id: string; k: string; v: string }
  | { op: "resetMat"; id: string }
  | { op: "addMat" }
  | { op: "delMat"; id: string }
  | { op: "setProf"; id: string; k: string; v: string }
  | { op: "addProf"; tool: string | null }
  | { op: "delProf"; id: string };
interface DbCase extends Case { steps: Step[] }

const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, fluteLen: 22, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, rampAngle: 3 },
  { id: "a2", name: "Flat 2 mm", type: "endmill", diameter: 2, shankDia: 3.175, flutes: 2, fluteLen: 8, stepZ: 0.5, feedrate: 600, rpm: 0, toolMat: "hss" },
  { id: "a3", name: "V 90°", type: "vbit", diameter: 6, angle: 90, tipDia: 0.1, flutes: 1, stepZ: 1, feedrate: 800, rpm: 18000 },
  { id: "a4", name: "Ball 3", type: "ball", diameter: 3, flutes: 2, fluteLen: 12, stepZ: 0.5, feedrate: 700, rpm: 20000 },
]);
const profiles = JSON.stringify([
  { id: "mpA", name: "Oak 6", feedrate: 1200, rpm: 18000, stepZ: 1.5, plungeFeed: 300, toolId: "a1", diameter: 6 },
  { id: "mpB", name: "Acrylic", feedrate: 900.5, rpm: 16000, stepZ: 0.8 },
]);
const materials = JSON.stringify({ edits: { mdf: { vc: 300, fzK: 0.012, fzMax: 0.09, ap: 0.6 } }, custom: [{ id: "c_old1", name: "My birch", vc: 250, fzK: 0.01, fzMax: 0.08, ap: 0.5 }] });
const base = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1", cnc_craft_mill_profiles: profiles, cnc_craft_materials: materials };
const empty = { format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes: [], machineMode: "mill" };

const CASES: DbCase[] = [
  {
    name: "materials-en", lang: "en", project: empty,
    settings: { ...base, cnc_craft_tool_settings: JSON.stringify({ minRpm: 8000, maxRpm: 24000, maxFeed: 2500, rigid: "normal", material: "hardwood" }) },
    steps: [
      { op: "setMat", id: "hardwood", k: "vc", v: "420" },
      { op: "setMat", id: "hardwood", k: "fzK", v: "0.03" },
      { op: "setMat", id: "hardwood", k: "fzMax", v: "abc" },
      { op: "setMat", id: "hardwood", k: "ap", v: "7.5" },
      { op: "setMat", id: "alu", k: "vc", v: "1" },
      { op: "setMat", id: "alu", k: "fzK", v: "" },
      { op: "setMat", id: "steel", k: "vc", v: "12.5e1" },
      { op: "setMat", id: "steel", k: "name", v: "Not for built-in" },
      { op: "resetMat", id: "mdf" },
      { op: "resetMat", id: "softwood" },
      { op: "addMat" },
      { op: "setMat", id: "c_old1", k: "name", v: "  Birch 18 mm  " },
      { op: "setMat", id: "c_old1", k: "name", v: "   " },
      { op: "setMat", id: "c_old1", k: "vc", v: "333.3" },
      { op: "delMat", id: "c_old1" },
      { op: "delMat", id: "alu" },
      { op: "resetMat", id: "hardwood" },
    ],
  },
  {
    name: "profiles-de", lang: "de", project: empty,
    settings: { ...base, cnc_craft_tool_settings: JSON.stringify({ minRpm: 0, maxRpm: 30000, maxFeed: 5000, rigid: "stiff", material: "acrylic" }) },
    steps: [
      { op: "setProf", id: "mpA", k: "name", v: "Eiche\tfein " },
      { op: "setProf", id: "mpA", k: "feedrate", v: "" },
      { op: "setProf", id: "mpA", k: "feedrate", v: "1350.5" },
      { op: "setProf", id: "mpA", k: "rpm", v: "-5" },
      { op: "setProf", id: "mpA", k: "stepZ", v: "250" },
      { op: "setProf", id: "mpA", k: "diameter", v: "" },
      { op: "setProf", id: "mpA", k: "plungeFeed", v: "0" },
      { op: "setProf", id: "mpB", k: "toolId", v: "a4" },
      { op: "setProf", id: "mpB", k: "toolId", v: "" },
      { op: "setProf", id: "mpB", k: "plungeFeed", v: "222" },
      { op: "addProf", tool: "a2" },
      { op: "addProf", tool: null },
      { op: "delProf", id: "mpB" },
      { op: "addMat" },
      { op: "setMat", id: "acrylic", k: "fzMax", v: "0.001" },
    ],
  },
];

async function runCase(c: DbCase) {
  await setupCase(c);
  let clock = 1765800000000, rnd = 0;
  Date.now = () => clock++;
  // Math.random: fixed sequence (ids only)
  Math.random = () => [0.123456789, 0.987654321, 0.55555, 0.31415926][rnd++ % 4];
  const TL = await import("../../src/toolLibrary.ts");
  const MP = await import("../../src/millProfiles.ts");
  const i18n = await import("../../src/i18n/i18n.ts");
  const t = i18n.t;
  const ls = (globalThis as any).localStorage;
  // example column of matdbh.rs (mm)
  const sample = { ...TL.typeGeom("endmill"), diameter: 6, flutes: 2, fluteLen: 22, toolMat: "carbide" };
  const example = (id: string) => {
    const r = TL.calcCutData(sample as any, id);
    return `S${r.rpm} · F${r.feedrate} · ${String(Number(r.stepZ.toFixed(2)))} mm` + (r.limited ? ` (${t("matdb.limited")})` : "");
  };
  const out: unknown[] = [];
  for (const s of c.steps) {
    let newId: string | null = null;
    switch (s.op) {
      case "setMat": TL.setMaterial(s.id, { [s.k]: s.k === "name" ? s.v : parseFloat(s.v) } as any); break;
      case "resetMat": TL.resetMaterial(s.id); break;
      case "addMat": {
        const cur = TL.toolSettings.material;
        newId = TL.addMaterial(t("matdb.newName", { from: TL.materialName(cur) }), cur);
        break;
      }
      case "delMat": TL.removeMaterial(s.id); break;
      case "setProf": {
        const up = (o: any) => MP.updateMillProfile(s.id, o);
        const v = parseFloat(s.v);
        if (s.k === "name") up({ name: s.v });
        else if (s.k === "toolId") { const tl = TL.getTool(s.v); up(tl ? { toolId: tl.id, diameter: tl.diameter } : { toolId: undefined }); }
        else if (s.k === "diameter" || s.k === "plungeFeed") up({ [s.k]: v > 0 ? v : undefined });
        else if (v > 0) up({ [s.k]: v });
        break;
      }
      case "addProf": {
        const tl: any = TL.toolForShape(s.tool ? { toolId: s.tool } : null) || TL.getTools()[0];
        const p = MP.addMillProfile({ name: t("mprof.newName"), toolId: tl.id, diameter: tl.diameter, feedrate: tl.feedrate, rpm: tl.rpm > 0 ? tl.rpm : 12000, stepZ: tl.stepZ, plungeFeed: tl.plungeFeed });
        newId = p ? p.id : null;
        break;
      }
      case "delProf": MP.removeMillProfile(s.id); break;
    }
    const mats = TL.MATERIALS.map(m => m.id);
    out.push({
      newId,
      materials: JSON.parse(JSON.stringify(TL.MATERIALS)),
      saved: JSON.parse(ls.getItem("cnc_craft_materials") ?? "null"),
      profiles: JSON.parse(JSON.stringify(MP.getMillProfiles())),
      material: TL.toolSettings.material,
      edited: mats.filter(id => TL.materialEdited(id)),
      names: mats.map(id => TL.materialName(id)),
      examples: mats.map(example),
      calc: TL.getTools().map(tl => mats.map(id => TL.calcCutData(tl, id))),
    });
  }
  return out;
}

if (process.argv[2]) {
  const c = CASES.find(x => x.name === process.argv[2])!;
  process.stdout.write(JSON.stringify(await runCase(c)));
} else {
  const all = CASES.map(c => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), c.name], { encoding: "utf8", maxBuffer: 1 << 28 });
    if (r.status !== 0) throw new Error(`${c.name}: ${r.stderr}`);
    return { ...c, out: JSON.parse(r.stdout) };
  });
  writeFileSync(new URL("./fixtures/matdb-twins.json", import.meta.url), JSON.stringify(all) + "\n");
  console.log(`matdb-twins.json: ${all.length} cases, ${all.reduce((n, c) => n + c.out.length, 0)} steps`);
}
