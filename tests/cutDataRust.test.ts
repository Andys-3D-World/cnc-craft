import "./rustGen.ts"; // loads the WebAssembly (stored lists are checked only in Rust)
// Cutting values: TypeScript (src/toolLibrary.ts: calcCutData, sanitize; src/millProfiles.ts) and Rust
// (src-tauri/src/cutdata.rs) must give the same values. This test pins the TypeScript answers in
// tests/fixtures/cutdata-cases.json.gz; `cargo test same_cut_data` runs the same jobs in Rust. The material list
// (materialsFrom) is only in Rust now: its pinned answers stay, materialsFrom asks the WebAssembly.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/cutDataRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Pfade ohne Endung und JSON ohne Attribut wie unter Vite (wie in nodeGraph.test.ts)
registerHooks({
  resolve(spec, ctx, next) {
    if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
      const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
      if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
    if (url.endsWith(".ts") && url.includes("/src/")) return {
      format: "module", shortCircuit: true,
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText
    };
    return next(url, ctx);
  }
});
const store = new Map<string, string>();
const G = globalThis as any;
G.localStorage ??= { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
G.window ??= { dispatchEvent() {}, addEventListener() {} };
G.CustomEvent ??= class { type: string; constructor(type: string) { this.type = type; } };
G.Event ??= class { type: string; constructor(type: string) { this.type = type; } };

const { profileFitsDiameter, resolveCut } = await import("./camParts.ts"); // only in Rust (cutdata.rs)
const tl = await import("../src/toolLibrary.ts");
const { listForRust } = await import("../src/layerCutsRust.ts");
const mp = await import("../src/millProfiles.ts");
const file = new URL("./fixtures/cutdata-cases.json.gz", import.meta.url);
const copy = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));

test("cutting values: pinned result for Rust (cutdata-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, job: Record<string, unknown>, want: unknown) => cases.push({ name, job: copy(job), want: copy(want) });

  // ---- Werkzeuge ----
  const tools = (name: string, raw: unknown) => add("tools: " + name, { op: "tools", raw }, listForRust(copy(raw), tl.sanitizeList(copy(raw))));
  tools("defaults", [{ id: "t1", name: "Schaftfräser", type: "endmill", diameter: 3, flutes: 1, stepZ: 1.5, feedrate: 1200, rpm: 18000, plungeFeed: 300, rampAngle: 3 }]);
  tools("every kind", tl.TOOL_TYPES.map((type, i) => ({ id: "k" + i, type })));
  tools("old list without kind", [{ id: "old", diameter: 4, stepZ: 1, feedrate: 800, rpm: 10000 }, { id: "old2" }]);
  tools("odd values", [
    { id: "a", type: "ENDMILL", diameter: "6", flutes: 0, shankDia: -2, fluteLen: 0, length: "x", helix: "left", angle: 400, tipDia: 9, cornerR: 9 },
    { id: "b", type: "vbit", diameter: 0, flutes: 20, angle: -5, tipDia: "0.3", rpm: null, feedrate: "", plungeFeed: true, rampAngle: 90, stepZ: -2 },
    { id: "c", type: "bullnose", diameter: 8, flutes: 2.5, cornerR: 6, wearOffset: 3, toolMat: "hss", coating: "tialn", notes: "n".repeat(600) },
    { id: "d", type: "taper", diameter: 1, wearOffset: -0.7, rpm: "0", coating: "gold", notes: 5, toolMat: "HSS" },
    { id: "e", type: "threadmill", diameter: 6, pitch: 20, threadSingle: false, neckDia: 9 },
    { id: "f", type: "threadmill", pitch: 0.1, threadSingle: "yes", neckDia: 0 },
    { id: "g", type: "endmill", diameter: 6, wearOffset: "abc", updated: 1700000000000.6, device: "dev-1!ä" },
    { id: "h", updated: -5, device: 7 },
    { id: "i", type: "endmill", diameter: 1, wearOffset: 0.8 }
  ]);
  tools("ids", [{ id: "" }, { id: "a b/c" }, { id: "ä😀" }, { id: "x".repeat(80) }, { id: 5 }, null, "t", { id: "ok_.-" }]);
  tools("not a list", { id: "t1" });

  // ---- Materialien ----
  const mats = (name: string, data: unknown) => add("materials: " + name, { op: "materials", data }, tl.materialsFrom(copy(data)));
  mats("empty", {});
  mats("null", null);
  mats("edits", { edits: { softwood: { vc: 700, fzK: 0.03, fzMax: 0.3, ap: 1.2 }, alu: { vc: 1, fzK: 5, fzMax: "0.1", ap: -1 }, steel: 0, mdf: { vc: "x" }, bogus: { vc: 5 } } });
  mats("custom", { custom: [{ id: "c_birke", name: "Birke", vc: 550, fzK: 0.02, fzMax: 0.2, ap: 0.8 }, { id: "c_birke", name: "doppelt" }, { id: "eiche", name: "ohne c_" },
    { id: "c_ä!x", name: "", vc: 99999 }, { id: "c_" + "y".repeat(50), name: "n".repeat(80) }, null, 5, { id: "softwood" }, { id: "c_2", name: 12 }] });
  mats("too many custom", { custom: Array.from({ length: 120 }, (_, i) => ({ id: "c_" + i, vc: 100 + i })) });
  mats("odd data", { edits: [1, 2], custom: "c_1" });
  mats("number", 5);

  // ---- Rechner ----
  // der Rechner nimmt immer die Liste des Fensters (MATERIALS; leer, bis das Programm startet) – hier mit einem eigenen Material
  tl.MATERIALS.push(...tl.materialsFrom({ custom: [{ id: "c_test", vc: 420, fzK: 0.019, fzMax: 0.18, ap: 0.7 }] })!);
  const list = tl.MATERIALS;
  const calc = (name: string, tool: any, material: string, st: any) => add("calc: " + name, { op: "calc", tool, materials: list, material, st }, tl.calcCutData(tool, material, st));
  const normal = { minRpm: 0, maxRpm: 24000, maxFeed: 3000, rigid: "normal" };
  for (const type of tl.TOOL_TYPES) for (const m of ["softwood", "alu", "acrylic", "steel"]) calc(`${type} ${m}`, tl.typeGeom(type), m, normal);
  calc("hss end mill", { ...tl.typeGeom("endmill"), toolMat: "hss" }, "hardwood", normal);
  calc("tiny tool, high rpm limit", { ...tl.typeGeom("endmill"), diameter: 0.3 }, "pcb", { ...normal, maxRpm: 12000 });
  calc("big tool, min rpm", { ...tl.typeGeom("facemill"), diameter: 60 }, "steel", { ...normal, minRpm: 8000 });
  calc("max rpm 0, max feed small", tl.typeGeom("endmill"), "foam", { minRpm: 0, maxRpm: 0, maxFeed: 500, rigid: "stiff" });
  calc("weak machine", tl.typeGeom("bullnose"), "mdf", { ...normal, rigid: "weak" });
  calc("light machine", tl.typeGeom("ball"), "plywood", { ...normal, rigid: "light" });
  calc("unknown rigidity and material", tl.typeGeom("endmill"), "nope", { ...normal, rigid: "rock" });
  calc("own material", tl.typeGeom("endmill"), "c_test", normal);
  calc("no flutes", { ...tl.typeGeom("endmill"), flutes: 0 }, "softwood", normal);
  calc("taper with big tip", { ...tl.typeGeom("taper"), tipDia: 5 }, "hardwood", normal);
  calc("thread mill multi", { ...tl.typeGeom("threadmill"), threadSingle: false, pitch: 0 }, "alu", normal);
  calc("drill shallow material", { ...tl.typeGeom("drill"), diameter: 8 }, "steel", normal);
  calc("reamer with min rpm", tl.typeGeom("reamer"), "alu", { ...normal, minRpm: 5000 });
  calc("vbit with a wide tip", { ...tl.typeGeom("vbit"), diameter: 2, tipDia: 1.5 }, "mdf", normal);
  calc("thinner than 0.2 mm", { ...tl.typeGeom("endmill"), diameter: 0.15 }, "pcb", normal);
  calc("thinner than 0.2 mm in foam", { ...tl.typeGeom("endmill"), diameter: 0.15 }, "foam", normal);
  calc("hss steel weak tiny", { ...tl.typeGeom("endmill"), diameter: 1, toolMat: "hss" }, "steel", { ...normal, rigid: "weak" });
  calc("flutes missing", (({ flutes, ...rest }) => rest)(tl.typeGeom("endmill") as any), "softwood", normal);
  calc("reamer with high min rpm", tl.typeGeom("reamer"), "alu", { ...normal, minRpm: 10000 });
  calc("vbit with short flutes", { ...tl.typeGeom("vbit"), fluteLen: 0.5 }, "foam", normal);
  calc("feed under 10", { ...tl.typeGeom("endmill"), diameter: 1, toolMat: "hss" }, "steel", { ...normal, maxRpm: 100, rigid: "weak" });
  calc("short flutes", { ...tl.typeGeom("endmill"), diameter: 10, fluteLen: 2 }, "foam", normal);

  // ---- Profile ----
  const profiles = (name: string, raw: unknown) => add("profiles: " + name, { op: "profiles", raw }, mp.sanitizeProfiles(copy(raw)));
  profiles("good", [{ id: "p1", name: "Alu 6mm", feedrate: 600, rpm: 18000, stepZ: 0.5, plungeFeed: 150, toolId: "t2", diameter: 6 }, { id: "p2", name: "MDF", feedrate: 2000, rpm: 16000, stepZ: 3 }]);
  profiles("odd", [
    { id: "a", name: "  Zeile\r\n\teins\t\tzwei  ", feedrate: "800", rpm: 1e9, stepZ: 500, plungeFeed: 0, diameter: 2000, toolId: "t 1/ä" },
    { id: "b", feedrate: true, rpm: 1, stepZ: 1 }, { id: "c", feedrate: "", rpm: 1, stepZ: 1 }, { id: "d", feedrate: 1, rpm: null, stepZ: 1 },
    { id: "", feedrate: 1, rpm: 1, stepZ: 1 }, { id: 7, name: 7, feedrate: [5], rpm: 1, stepZ: 1, toolId: 5 }, { id: "e", name: "", feedrate: 1, rpm: 1, stepZ: 1 },
    null, "p", [], { id: "a", name: "double", feedrate: 1, rpm: 1, stepZ: 1 }, { id: "f", name: "x".repeat(80), feedrate: -1, rpm: 1, stepZ: 1 }
  ]);
  profiles("too many", Array.from({ length: 450 }, (_, i) => ({ id: "p" + (i % 260), feedrate: 100 + i, rpm: 10000, stepZ: 1 })));
  profiles("not a list", { id: "p1" });
  profiles("valid ones only after 400 broken", [...Array.from({ length: 400 }, () => ({ id: "bad" })), ...Array.from({ length: 10 }, (_, i) => ({ id: "late" + i, feedrate: 500, rpm: 9000, stepZ: 1 }))]);

  // ---- Anwenden, Auflösen ----
  const tool = { id: "t2", type: "endmill", diameter: 6, fluteLen: 8, plungeFeed: 250, feedrate: 1500, rpm: 12000, stepZ: 2 };
  const make = (name: string, tl2: any, v: any, label: any, src: any, st: any) => add("make: " + name, { op: "make", tool: tl2, v, label, src, st }, mp.makeCutData(tl2, v, label, src, st));
  make("plain", tool, { feedrate: 1000, rpm: 15000, stepZ: 2 }, "Alu", "p:p1", normal);
  make("over the limits", tool, { feedrate: 9000, rpm: 40000, stepZ: 20, plungeFeed: 5000 }, "Fast", "m:softwood", normal);
  make("under min rpm", tool, { feedrate: 100, rpm: 100, stepZ: 0.01 }, "Slow", "m:steel", { ...normal, minRpm: 6000, maxFeed: 0 });
  make("drill share", { ...tool, type: "drill", plungeFeed: 0 }, { feedrate: 333, rpm: 5000, stepZ: 1 }, "x".repeat(80), "s".repeat(100), normal);
  make("plunge share under 10", { ...tool, plungeFeed: 0 }, { feedrate: 10, rpm: 15000, stepZ: 1 }, "Slow", "m:x", normal);
  make("vbit keeps step", { ...tool, type: "vbit", fluteLen: 1 }, { feedrate: 1000, rpm: 15000, stepZ: 3 }, 5, undefined, normal);
  const resolve = (name: string, raw: any, tl2: any, st: any) => add("resolve: " + name, { op: "resolve", raw, tool: tl2, st }, resolveCut(raw, tl2, st));
  const cd = { toolId: "t2", d: 6, feedrate: 900, rpm: 16000, stepZ: 1.5, label: "Alu", src: "p:p1" };
  resolve("fits", cd, tool, normal);
  resolve("with plunge", { ...cd, plungeFeed: 4000 }, tool, { ...normal, maxFeed: 2000 });
  resolve("other tool", { ...cd, toolId: "t3" }, tool, normal);
  resolve("other diameter", { ...cd, d: 6.002 }, tool, normal);
  resolve("diameter just inside", { ...cd, d: 6.0009 }, tool, normal);
  resolve("no tool", cd, null, normal);
  resolve("broken data", { ...cd, rpm: "fast" }, tool, normal);
  resolve("not an object", "cut", tool, normal);
  resolve("label missing", { toolId: "t2", d: 6, feedrate: 900, rpm: 16000, stepZ: 1.5, label: null }, tool, normal);
  resolve("tool id a number", cd, { ...tool, id: 2 }, normal);
  const fits = (name: string, profile: any, diameter: number) => add("fits: " + name, { op: "fits", profile, diameter }, profileFitsDiameter(profile, diameter));
  fits("same", { diameter: 6 }, 6); fits("other", { diameter: 6 }, 6.01); fits("none", {}, 3); fits("zero", { diameter: 0 }, 3);

  assert.ok(cases.length >= 80, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/cutDataRust.test.ts after a wanted change");
});
