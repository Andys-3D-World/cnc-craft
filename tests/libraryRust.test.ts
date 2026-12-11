// Laser layers, plasma cuts, tools, mill profiles, stock plate, rotary hints and the look of the materials: value limits,
// defaults, built-in tables and "is this entry already there" are calculated only in Rust (src-tauri/src/layercuts.rs,
// cutdata.rs, stockgrid.rs, rotarystock.rs, src-wasm/mattable.rs). The answers were pinned from the old TypeScript
// (tests/fixtures/library-pinned.json.gz); the window functions must still give exactly them.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { pinned } from "./pinned.ts";
import { rustNow } from "../src/wasm/rustNow.ts";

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
G.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
G.window ??= { dispatchEvent() {}, addEventListener() {} };
G.document ??= { getElementById: () => null, addEventListener() {}, body: { classList: { toggle() {}, add() {}, remove() {}, contains: () => false } }, documentElement: { style: {}, dataset: {} } };
G.CustomEvent ??= class { type: string; constructor(type: string) { this.type = type; } };
G.Event ??= class { type: string; constructor(type: string) { this.type = type; } };

const ll = await import("../src/laserLayers.ts");
const pc = await import("../src/plasmaCuts.ts");
const tl = await import("../src/toolLibrary.ts");
const mp = await import("../src/millProfiles.ts");
const so = await import("../src/scanOffset.ts");
const mv = await import("../src/materialView.ts");
const st = await import("../src/stock.ts");
const ro = await import("../src/rotary.ts");

const i18n = await import("../src/i18n/i18n.ts");
const { encode } = await import("../src/stockCore.ts");
// eigene „Sprache“: jeder Text ist sein Schlüssel – die Ergebnisse hängen nicht an Übersetzungen
store.set("cnc_craft_custom_languages", JSON.stringify({ xx: Object.fromEntries([...["laser.defEngrave", "laser.defMark", "laser.defCut", "plasma.def2", "plasma.def4", "plasma.def6", "lib.default1", "lib.default2"].map(k => [k, k]),
  ["lib.copyName", "{name} copy"], ["rot.acrossFaces", "across {n}"], ["rot.coneBeyond", "beyond {n} {l}"]]) }));
store.set("cnc_craft_language", "xx");
i18n.initI18n();

const copy = (v: unknown) => (v === undefined ? "undefined" : JSON.parse(JSON.stringify(v)));
/** Kennungen und Uhrzeit fest, damit die Ergebnisse gleich bleiben */
function fixed<T>(f: () => T): T {
  const r = Math.random, n = Date.now;
  let seed = 7;
  Math.random = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
  Date.now = () => 1765000000000;
  store.set("cnc_craft_sync_device", "dtest");
  try { return f(); } finally { Math.random = r; Date.now = n; }
}

/** alles, was die Fenster-Funktionen liefern */
function collect() {
  const out: Record<string, unknown[]> = {};
  const put = (group: string, v: unknown) => { (out[group] ??= []).push(copy(v)); };

  // ---- Laser ----
  for (const raw of [undefined, "[]", "not json", "5", '[{"id":"L1","name":"X","mode":"fill"},{"id":""},{"id":"L1"}]']) fixed(() => {
    store.clear();
    if (raw !== undefined) store.set("cnc_craft_laser_layers", raw);
    ll.initLaserLayers();
    put("laser init", [ll.getLayers(), ll.activeLayer?.name, store.get("cnc_craft_laser_layers") !== undefined]);
  });
  const resetLaser = () => { ll.setLaserSettings({ sMax: 1000, dynamic: true, avoidCut: false, optimizeOrder: true, cornerPower: false, cornerAccel: 1000, cornerMin: 20, kerf: 0, scanOffsets: [] }); };
  const odd: any[] = [0, 1, -1, 0.4, 0.5, 12.5, 333.3333333333, 1e9, -1e9, NaN, Infinity, null, "", "7", "x", " 12 ", true, false, [], [3], {}, "1e3"];
  for (const v of odd) {
    for (const k of ["sMax", "cornerAccel", "cornerMin", "kerf", "cornerPower", "dynamic", "avoidCut", "optimizeOrder", "scanOffsets"]) {
      if (typeof v === "number" && !Number.isFinite(v) && ["dynamic", "avoidCut", "optimizeOrder"].includes(k)) continue;
      resetLaser();
      ll.setLaserSettings({ [k]: v } as any);
      put("laser set", [k, String(v), { ...ll.laserSettings }]);
    }
  }
  resetLaser();
  ll.setLaserSettings({});
  ll.setLaserSettings({ sMax: undefined, dynamic: undefined, scanOffsets: undefined });
  put("laser set", { ...ll.laserSettings });
  const scan: any[] = [undefined, null, "x", {}, [], [{ speed: 3000, mm: 0.2 }, { speed: 1000, mm: 0.1 }, { speed: "x", mm: 1 }], [{ speed: "500", mm: "0.25" }, { speed: 500, mm: -9 }, { speed: 100000.5, mm: 1 }, { speed: 0, mm: 1 }],
    [null, 5, "a", [], { speed: 10 }, { mm: 1 }, { speed: 20, mm: null }, { speed: null, mm: 1 }, { speed: true, mm: 1 }, { speed: 0.1, mm: 5 }], Array.from({ length: 60 }, (_, i) => ({ speed: 7000 - i * 10, mm: i / 100 }))];
  for (const s of scan) put("scan clean", rustNow("layer_cuts_check", { job: { op: "scanClean", raw: s ?? null } }));
  for (const s of ["", "Unsinn, 1000:abc", "1000:0.1, 3000=0.2; 500 : -0.05\n 800:.5", "1.2.3:4.5.6", ".:1", "5.:.5", "1000:-", "1000:--1", "-5:1", " 1000 : 0.2﻿", "1e3:1", "1000:0.1:2", "1,2", "1000:0.1\r\n2000:0.2\r", "100000:9", "100001:1",
    "9".repeat(400) + ":1", Array.from({ length: 70 }, (_, i) => `${i % 3 ? i : "."}:${i / 10}`).join(";")]) put("scan parse", so.parseScanText(s));
  for (const p of [undefined, [], [{ speed: 1000, mm: 0.12345 }, { speed: 0.5, mm: -0.0001 }, { speed: 1e21, mm: 2 }]]) put("scan format", so.formatScanText(p as any));
  for (const raw of ["null", "5", "[]", '"x"', "{}", "broken", '{"sMax":255.5,"dynamic":false,"avoidCut":1,"optimizeOrder":"x","cornerPower":true,"cornerAccel":"80","cornerMin":null,"kerf":3,"scanOffsets":[{"speed":100,"mm":0.1}]}',
    '{"sMax":"800","dynamic":null,"cornerPower":"yes","cornerAccel":1,"cornerMin":150,"kerf":-1,"scanOffsets":null}']) {
    resetLaser();
    store.set("cnc_craft_laser_settings", raw);
    ll.initLaserLayers();
    put("laser load", [raw, { ...ll.laserSettings }]);
  }
  resetLaser();

  // ---- Plasma ----
  for (const raw of [undefined, "[]", "nope", '[{"id":"P9","speed":"700"}]']) fixed(() => {
    store.clear();
    if (raw !== undefined) store.set("cnc_craft_plasma_cuts", raw);
    pc.initPlasmaCuts();
    put("plasma init", [pc.getCuts(), pc.activeCut?.name]);
  });
  const S0 = { ...pc.plasmaSettings };
  put("plasma defaults", S0);
  for (const v of [...odd, "external", "grblhal", "none", "M7", "M8", "m7"]) {
    for (const k of Object.keys(S0).filter(k => !ADDED.includes(k))) {
      if (typeof v === "number" && !Number.isFinite(v) && ["useZ", "probe", "avoidCut", "optimizeOrder", "spread"].includes(k)) continue;
      pc.setPlasmaSettings(S0, false);
      pc.setPlasmaSettings({ [k]: v } as any, false);
      put("plasma set", [k, String(v), { ...pc.plasmaSettings }]);
    }
  }
  pc.setPlasmaSettings(S0, false);
  pc.setPlasmaSettings({ safeZ: undefined, thc: undefined, unknown: 5 } as any);
  put("plasma set", { ...pc.plasmaSettings });
  for (const raw of ["null", "[]", "5", "{}", "broken", '{"safeZ":"25","thc":"external","spotTime":5,"probeDist":null,"spread":1,"x":2}']) {
    pc.setPlasmaSettings(S0, false);
    store.set("cnc_craft_plasma_settings", raw);
    pc.initPlasmaCuts();
    put("plasma load", [raw, { ...pc.plasmaSettings }]);
  }
  pc.setPlasmaSettings(S0, false);

  // ---- Werkzeuge ----
  fixed(() => {
    store.clear();
    tl.initToolLibrary();
    put("tools init", [tl.getTools(), tl.activeTool?.name, tl.MATERIALS, { ...tl.toolSettings }]);
  });
  for (const k of tl.TOOL_TYPES) put("tool types", [k, tl.typeGeom(k)]);
  const T0 = { ...tl.toolSettings };
  for (const v of [...odd, "weak", "stiff", "makita", "own", "alu", "steel", "d".repeat(200), "😀".repeat(70)]) {
    for (const k of Object.keys(T0)) {
      tl.setToolSettings(T0);
      tl.setToolSettings({ [k]: v } as any);
      put("tool set", [k, String(v), { ...tl.toolSettings }]);
    }
  }
  tl.setToolSettings(T0);
  tl.setMaterial("alu", { vc: 300 });
  tl.setMaterial("steel", { vc: 80 });
  fixed(() => { tl.addMaterial("  Birke  ", "mdf"); });
  put("materials", [tl.MATERIALS, store.get("cnc_craft_materials"), tl.MATERIALS.map(m => tl.materialEdited(m.id))]);
  tl.resetMaterial("alu");
  put("materials", [tl.MATERIALS, store.get("cnc_craft_materials"), tl.materialEdited("nope")]);

  // ---- „gibt es schon“ beim Übernehmen ----
  const times = (o: any) => JSON.parse(JSON.stringify(o, (k, v) => (k === "updated" || k === "device" ? undefined : v)));
  fixed(() => {
    const base = { name: "A", type: "endmill", flutes: 2, diameter: 6, stepZ: 2, feedrate: 1000, rpm: 12000 };
    const shapes: any[] = [{ toolId: "t1" }, { toolId: "n1", cutData: { toolId: "n1" } }, { toolId: "n2" }, { toolId: "n9" }, { toolId: "zz" }, {}];
    const n = tl.mergeProjectTools([{ id: "t1", ...base }, { id: "n1", ...base, diameter: 6.0000001 }, { id: "n2", ...base, stepZ: 2.00001 }, { id: "n2", ...base, rpm: 1 }, { ...tl.getTools()[0], id: "n9" }, { id: "n10", ...base, name: "B", type: "ball", flutes: 3 },
      { id: "n11", ...base, coating: "tin" }, { id: "n12", ...base, feedrate: 1001 }], shapes);
    put("merge tools", [n, times(tl.getTools()), shapes]);
    put("merge tools", [tl.mergeProjectTools("x", []), tl.importToolLibrary({ tools: [{ id: "a", name: "1" }, { id: "a", name: "2" }], active: "a", settings: { minRpm: 50, maxRpm: "x" } }, true), times(tl.getTools()), tl.activeTool?.name, { ...tl.toolSettings }]);
    put("merge tools", [tl.importToolLibrary({ tools: [{ id: "a", name: "1" }, { id: "b", name: "3" }] }, false), times(tl.getTools())]);
  });
  fixed(() => {
    store.clear(); ll.initLaserLayers();
    const base = { name: "A", mode: "line", power: 50, speed: 500, passes: 2 };
    const shapes: any[] = [{ laserLayerId: "L1" }, { laserLayerId: "n1" }, { laserLayerId: "n3" }, {}];
    const n = ll.mergeProjectLayers([{ id: "L1", ...base }, { id: "n1", ...base, color: "#123456" }, { id: "n2", ...base, zStep: 0.1 }, { id: "n3", ...base, zStep: 0.1, air: true }, { id: "n4", ...base, overcut: 1 }, { id: "n5", ...base, fillKind: "cross" },
      { id: "n6", ...base, passes: 1 }, { id: "n7", ...base, power: 51 }, { id: "n8", ...base, speed: 501 }, { id: "n9", ...base, mode: "fill" }, { id: "n10", ...base, name: "a" }], shapes);
    put("merge layers", [n, times(ll.getLayers()), shapes]);
    put("merge layers", [ll.importLaserLibrary({ layers: [{ id: "a" }, { id: "a", name: "2" }], active: "a", settings: { sMax: 255.4, kerf: 1 } }, true), times(ll.getLayers()), { ...ll.laserSettings }]);
    const l = ll.addLayer({ name: "neu" }); ll.duplicateLayer(l.id); ll.ensureLayerBefore("fold", { name: "Falten" }, "a"); ll.ensureLayerBefore(l.id, { name: "x" }, "a"); ll.moveLayer("a", 1);
    for (let i = 0; i < 12; i++) ll.addLayer({});
    ll.ensureLayerBefore("fold2", { name: "Falten 2" }, "a"); ll.duplicateLayer("a"); ll.updateLayer("a", { power: 500 }); ll.removeLayer("fold");
    put("merge layers", [times(ll.getLayers()), ll.activeLayer?.id]);
  });
  resetLaser();
  fixed(() => {
    store.clear(); pc.initPlasmaCuts();
    const base = { name: "A", speed: 500, kerf: 2, pierceDelay: 1, leadOut: 0 };
    const shapes: any[] = [{ plasmaCutId: "P1" }, { plasmaCutId: "n1" }, {}];
    const n = pc.mergeProjectCuts([{ id: "P1", ...base }, { id: "n1", ...base, amps: 5 }, { id: "n2", ...base, leadOut: 1 }, { id: "n3", ...base, pierceDelay: 2 }, { id: "n4", ...base, kerf: 3 }, { id: "n5", ...base, speed: 1 }, { id: "n6", ...base, name: "B" }], shapes);
    put("merge cuts", [n, times(pc.getCuts()), shapes]);
    for (let i = 0; i < 10; i++) pc.addCut({});
    pc.duplicateCut("n1"); pc.moveCut("n1", -1);
    put("merge cuts", times(pc.getCuts()));
  });
  fixed(() => {
    const p = { name: "A", feedrate: 100, rpm: 200, stepZ: 1 };
    const n = mp.importMillProfiles([{ id: "a", ...p }, { id: "b", ...p }, { id: "c", ...p, plungeFeed: 5 }, { id: "d", ...p, diameter: 3 }, { id: "e", ...p, diameter: 3, toolId: "t" }, { id: "f", ...p, stepZ: 2 }, { id: "g", ...p, rpm: 2 }, { id: "h", ...p, feedrate: 3 }, { id: "i", ...p, name: "B" }], false);
    put("merge profiles", [n, mp.getMillProfiles().slice()]);
    put("merge profiles", [mp.importMillProfiles([{ id: "a", ...p, rpm: 9 }, ...Array.from({ length: 190 }, (_, i) => ({ id: "k" + i, ...p, rpm: 1000 + i }))], false), mp.importMillProfiles(Array.from({ length: 20 }, (_, i) => ({ id: "m" + i, ...p, rpm: 5000 + i })), false), mp.getMillProfiles().slice()]);
    mp.importMillProfiles([], true);
  });
  const cd = { toolId: "t1", d: 6, feedrate: 100, rpm: 100, stepZ: 1, label: "L".repeat(99), src: "s".repeat(99), extra: 1 };
  for (const x of [undefined, null, 5, "x", [], {}, cd, { ...cd, toolId: 5 }, { ...cd, d: undefined }, { ...cd, plungeFeed: "30", label: null, src: undefined }, { ...cd, label: 5, src: ["a", 1] }, ...odd.flatMap(v => [{ ...cd, rpm: v }, { ...cd, plungeFeed: v }, { ...cd, d: v, stepZ: v }])])
    put("cut data", mp.cleanCutData(x));

  // ---- Materialien der Anzeige ----
  put("looks", [mv.materialOptionsHtml((k: string) => "<" + k + ">", "oak"), mv.materialById("birch"), mv.materialById("x"), mv.materialById("steel"), mv.materialView()]);
  put("looks", [...mv.materialOptionsHtml((k: string) => k).matchAll(/value="([^"]+)"/g)].map(m => { const x = mv.materialById(m[1])!; return [x, mv.isWoody(x)]; }));

  // ---- Platte ----
  const plate = (s: any) => ({ ...s, used: [s.used.length, st.usedPercent(s), Array.from(s.used as Uint8Array).findIndex(v => v)], version: 0 });
  let bed = 0;
  const load = (raw: unknown) => { bed++; store.set("cnc_craft_stock_mill_bed" + bed, typeof raw === "string" ? raw : JSON.stringify(raw)); put("plate load", [raw, plate(st.getStock("mill", bed))]); };
  put("plate load", plate(st.getStock("mill", 99)));
  const good = { w: 100, h: 50, cell: 0.5, used: encode(Uint8Array.from({ length: 20000 }, (_, i) => (i % 7 < 3 && i > 1000 ? 1 : 0))), jobs: Array.from({ length: 60 }, (_, i) => ({ date: "d" + i, label: "j", percent: i })), undo: "1", undos: ["a", 5, "b", null], x: 5, y: -3.5, thick: 12, own: true };
  for (const r of ["null", "5", "[]", "broken", "{}", good, { ...good, cell: 0.6 }, { ...good, w: "100" }, { ...good, w: -5, h: -9 }, { ...good, w: 0 }, { ...good, w: 1210, cell: 1.1 }, { ...good, w: 5000, h: 100, cell: 4.2 }, { ...good, cell: "0.5" },
    { ...good, jobs: "x", undo: 5, undos: "a", x: "7", y: null, thick: "3", own: 1 }, { ...good, x: 20000, y: -20001, thick: 1000.1, used: null }, { ...good, thick: -1, used: 0, undos: Array.from({ length: 30 }, (_, i) => "u" + i), x: "a" }, { ...good, thick: 1000, used: "" }]) load(r);
  st.setStockBed(500);
  for (const [w, h] of [[300, 200], [0.2, 0.2], [1200, 600], [1200.1, 5], [2400, 1200], [10000, 1], [333.3, 777.7]]) { st.newOwnPlate(w, h); put("plate new", plate(st.getStock())); }
  for (const p of [{ x: 5 }, { y: -7, thick: 3 }, { x: 20001, y: 20000, thick: 1000.5 }, { x: NaN, thick: NaN }, { thick: 0 }, { thick: -1 }, {}, { x: -20000, y: undefined }]) { st.setStockPose(p); put("plate pose", plate(st.getStock())); }
  st.newPlate(); put("plate new", plate(st.getStock()));
  st.newPlate(50, 0); put("plate new", plate(st.getStock()));
  st.resetPlate(); put("plate new", plate(st.getStock()));

  // ---- Drehachse ----
  const boxes = [null, { minX: 0, minY: 0, maxX: 100, maxY: 100 }, { minX: -5, minY: 10, maxX: 20, maxY: 700 }, { minX: 100, minY: 200, maxX: 900, maxY: 900 }, { minX: 10, minY: -2, maxX: 700, maxY: 60 }, { minX: 0, minY: 0, maxX: 3000, maxY: 3000 }, { minX: -0.005, minY: -0.005, maxX: 50, maxY: 2 }];
  const R0 = { ...ro.rotary };
  for (const p of [{}, { along: "y" }, { shape: "rect", width: 30, height: 20 }, { shape: "poly", sides: 6, flats: 30 }, { shape: "poly", sides: 5.4, flats: 12, along: "y" }, { shape: "cone", d0: 60, d1: 20, coneLen: 90 }, { shape: "cone", d0: 10, d1: 80, coneLen: 50, along: "y" }, { sides: 99, flats: -1, d0: 0 }, { sides: 0, width: NaN }, { diameter: 20 }] as any[]) {
    ro.setRotary({ ...R0, ...p });
    put("rotary", [p, { ...ro.rotary }, ro.circumference(), ro.outsideBand(boxes, b => b), ro.stockShapeWarnings(boxes, b => b), ro.outsideBand([], b => b), boxes.map(b => [ro.outsideBand([b], x => x), ro.stockShapeWarnings([b], x => x)])]);
  }
  ro.setRotary(R0);
  return out;
}

// settings added since the fixture was written: off by default, so an answer with them switched off means the same
const ADDED = ["shareCuts"];
const want = pinned<Record<string, unknown[]>>("library", process.env.PIN_OLD ? collect : undefined);
const got = collect();
const drop = (v: unknown): unknown =>
  Array.isArray(v) ? v.map(drop) : v && typeof v === "object" ? Object.fromEntries(Object.entries(v).filter(([k, x]) => !(ADDED.includes(k) && x === false)).map(([k, x]) => [k, drop(x)])) : v;
for (const g of Object.keys(want)) test(`library in Rust: ${g} (${want[g].length} pinned answers)`, () => {
  assert.equal(got[g]?.length, want[g].length);
  want[g].forEach((w, i) => assert.deepStrictEqual(drop(JSON.parse(JSON.stringify(got[g][i]))), JSON.parse(JSON.stringify(w)), `${g} ${i}`));
});
