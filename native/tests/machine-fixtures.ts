// REFERENCE OF THE MACHINE WIZARD for the twin test of the native trial app (native/src/machprof.rs).
// "Apply" in the wizard (src-ui/mwflow.rs, Leptos, needs the browser) sets the laser values of the chosen machine with
// setLaserSettings({ sMax, dynamic }) of src/laserLayers.ts after the start-up loader initLaserLayers() – this script runs
// exactly those two functions of the app (Rust as WebAssembly checks the values, as in the window) and records what is in
// localStorage afterwards: cnc_craft_laser_layers, cnc_craft_active_laser_layer, cnc_craft_laser_settings.
// It also records the machine and brand tables the app reads (src/machines/profiles.ts) and the profile names
// (profile_name in mwflow.rs, written out below with the app's own t()).
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/machine-fixtures.ts
// writes native/tests/fixtures/machine-twins.json; `cd native && cargo test --release machprof` compares.
// Each case runs in its own node process: laserLayers.ts reads its settings once, when it is loaded.
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

interface Case { name: string; lang: string; settings: Record<string, string>; profile: string; sMax?: number; dynamic?: boolean }

const ownLayers = JSON.stringify([
  { id: "a", name: "Gravur fein", color: "#ff0000", mode: "line", power: 30, speed: 1500, passes: 1 },
  { id: "b", name: "Schnitt 3 mm", color: "#0000ff", mode: "line", power: 100, speed: 300, passes: 2, airAssist: true },
]);
const CASES: Case[] = [
  { name: "fresh-custom-laser", lang: "en", settings: {}, profile: "custom-laser" },
  { name: "marlin-over-own-values", lang: "de", profile: "ender3",
    settings: { cnc_craft_laser_layers: ownLayers, cnc_craft_active_laser_layer: "b", cnc_craft_laser_settings: JSON.stringify({ sMax: 1000, dynamic: true, kerf: 0.15, cornerPower: true, cornerMin: 35, shareCuts: true }) } },
  { name: "ruida-typed-smax", lang: "fr", profile: "co2-ruida", sMax: 301, dynamic: false,
    settings: { cnc_craft_laser_layers: ownLayers, cnc_craft_laser_settings: JSON.stringify({ sMax: 255, dynamic: false, optimizeOrder: false }) } },
  // settings but no layers: the app makes the three default layers and forgets the stored settings
  { name: "no-layers-reset", lang: "nl", profile: "xtool-d1", settings: { cnc_craft_laser_settings: JSON.stringify({ sMax: 255, kerf: 0.2 }), cnc_craft_active_laser_layer: "L3" } },
  { name: "odd-stored-values", lang: "pl", profile: "k40-grbl", sMax: 1000, dynamic: true,
    settings: { cnc_craft_laser_layers: ownLayers, cnc_craft_active_laser_layer: "zz", cnc_craft_laser_settings: JSON.stringify({ sMax: "abc", dynamic: "yes", cornerAccel: -5, kerf: 9 }) } },
];

async function runCase(c: Case) {
  const SRC = new URL("../../src/", import.meta.url).href;
  registerHooks({
    resolve(spec, ctx, next) {
      if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
        const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
        if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
      }
      return next(spec, ctx);
    },
    load(url, ctx, next) {
      if (url === SRC + "main.ts") return { format: "module", shortCircuit: true, source: "export const state = { shapes: [] };" };
      if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
      if (url.endsWith(".ts") && url.includes("/src/")) {
        const source = ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
        return { format: "module", shortCircuit: true, source };
      }
      return next(url, ctx);
    },
  });
  const g = globalThis as any, store = new Map<string, string>(Object.entries({ ...c.settings, cnc_craft_language: c.lang }));
  g.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
  g.window = g; g.addEventListener = () => {}; g.dispatchEvent = () => true;
  g.CustomEvent = class { type: string; constructor(type: string) { this.type = type; } };
  g.Event = class { type: string; constructor(type: string) { this.type = type; } };
  const any = (): any => new Proxy(function () {}, { get: (_t, k) => (k === Symbol.toPrimitive ? () => "" : k === "then" ? undefined : any()), apply: () => any(), construct: () => any(), set: () => true });
  g.document = new Proxy({}, { get: (_t, k) => (k === "getElementById" || k === "querySelector" ? () => null : k === "querySelectorAll" ? () => [] : any()) });
  const { loadRustNow } = await import("../../src/wasm/rustNow.ts");
  if (!await loadRustNow(readFileSync(new URL("../../public/wasm/cnc_core.wasm", import.meta.url)))) throw new Error("public/wasm/cnc_core.wasm missing – node scripts/buildWasm.mjs");
  const i18n = await import("../../src/i18n/i18n.ts");
  i18n.initI18n();
  const PR = await import("../../src/machines/profiles.ts");
  const profiles = PR.profiles(), brands = PR.brands();
  const p = profiles.find(x => x.id === c.profile);
  if (!p) throw new Error("no profile " + c.profile);
  const LL = await import("../../src/laserLayers.ts");
  LL.initLaserLayers();
  // apply_machine → set_laser: the values of the result object (sMax rounded from the field, dynamic from the tick box)
  LL.setLaserSettings({ sMax: c.sMax ?? p.sMax, dynamic: c.dynamic ?? p.dynamic });
  const after: Record<string, string | null> = {};
  for (const k of ["cnc_craft_laser_layers", "cnc_craft_active_laser_layer", "cnc_craft_laser_settings"]) after[k] = store.get(k) ?? null;
  // profile_name (mwflow.rs): model (modelKey translated), brand in front unless "custom"
  const brandName = (id: string) => { const b = brands.find(x => x.id === id); return !b ? id : b.nameKey ? i18n.t(b.nameKey) : b.name || id; };
  const names = profiles.map(q => { const model = q.modelKey ? i18n.t(q.modelKey) : q.model || q.id; return q.brand === "custom" ? model : `${brandName(q.brand)} ${model}`; });
  return { after, names, profiles, brands };
}

const here = fileURLToPath(import.meta.url);
const one = process.argv[2];
if (one) {
  const c = CASES.find(x => x.name === one)!;
  process.stdout.write(JSON.stringify(await runCase(c)));
} else {
  const out: unknown[] = [];
  let tables: unknown = null;
  for (const c of CASES) {
    const r = spawnSync(process.execPath, [here, c.name], { encoding: "utf8", maxBuffer: 64 << 20 });
    if (r.status !== 0) throw new Error(c.name + ": " + r.stderr);
    const res = JSON.parse(r.stdout);
    tables ??= { profiles: res.profiles, brands: res.brands };
    out.push({ ...c, after: res.after, names: res.names });
  }
  const file = new URL("./fixtures/machine-twins.json", import.meta.url);
  writeFileSync(file, JSON.stringify({ tables, cases: out }, null, 1) + "\n");
  console.log(`machine-twins.json: ${out.length} cases`);
}
