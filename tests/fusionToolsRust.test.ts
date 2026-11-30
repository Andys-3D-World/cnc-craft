// Fusion 360 tool libraries: TypeScript (src/fusionTools.ts) and Rust (src-tauri/src/fusiontools.rs) must read the same
// tools. This test pins the TypeScript answers in tests/fixtures/fusiontools-cases.json.gz; `cargo test same_tools` runs
// the same libraries in Rust.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/fusionToolsRust.test.ts
import "./rustGen.ts"; // loads the WebAssembly (Fusion libraries are read only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { fusionSummary } from "../src/fusionToolsRust.ts";
import { fusionToTools } from "../src/fusionTools.ts";

const file = new URL("./fixtures/fusiontools-cases.json.gz", import.meta.url);

const endmill = (over: Record<string, unknown> = {}, geo: Record<string, unknown> = {}) => ({
  type: "flat end mill", unit: "millimeters", guid: "g-1", description: "VHM Schaftfräser 6 mm Z2 TiAlN", BMC: "carbide", GRADE: "",
  "product-id": "SF-6-2", "product-link": "https://example.com/sf6",
  geometry: { DC: 6, SFDM: 6, LCF: 18, OAL: 60, NOF: 2, RE: 0, TA: 0, SIG: 118, ...geo },
  "start-values": { presets: [
    { name: "Aluminium", n: 18000, v_f: 900, v_f_plunge: 300, "use-stepdown": true, stepdown: 1.5 },
    { name: "Hartholz / hardwood", n: 20000.4, v_f: 2400.6, v_f_plunge: 800, "use-stepdown": false, stepdown: 4 },
    { name: "MDF", n: 21000, v_f: 3000 }] },
  ...over
});

test("Fusion tools: pinned result for Rust (fusiontools-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const add = (name: string, data: unknown, material = "softwood") => cases.push({ name, job: JSON.parse(JSON.stringify({ data, material })), want: fusionSummary(JSON.parse(JSON.stringify(data ?? null)), material) });

  add("one end mill, wood", { data: [endmill()] });
  for (const m of ["alu", "hardwood", "mdf", "plywood", "brass", "steel", "pom", "hdpe", "foam", "acrylic", "softplastic", "pcb", "unknown"]) add("material " + m, { data: [endmill()] }, m);
  add("every kind", { data: [
    endmill({ guid: "a" }),
    endmill({ guid: "b", type: "ball end mill", description: "Kugel 3mm" }, { DC: 3 }),
    endmill({ guid: "c", type: "Bull Nose End Mill" }, { RE: 0.5 }),
    endmill({ guid: "d", type: "chamfer mill", description: "" }, { TA: 45, "tip-diameter": 0.2 }),
    endmill({ guid: "e", type: "chamfer mill" }, { TA: "30" }),
    endmill({ guid: "f", type: "face mill" }, { DC: 40 }),
    endmill({ guid: "g", type: "drill" }, { SIG: 140 }),
    endmill({ guid: "h", type: "spot drill" }, { SIG: undefined }),
    endmill({ guid: "i", type: "reamer" }),
    endmill({ guid: "j", type: "counter sink" }, { SIG: 90 }),
    endmill({ guid: "k", type: "thread mill" }, { TP: 1.25, NT: 1, "thread-profile-angle": 55, "shoulder-length": 9 }),
    endmill({ guid: "l", type: "thread mill", shaft: { segments: [{ "lower-diameter": 4.5 }] } }, { TP: 1, NT: 1 }),
    endmill({ guid: "m", type: "thread mill", shaft: { segments: [{ "lower-diameter": 8 }] } }, { NT: 3 }),
    endmill({ guid: "n", type: "holder" }),
    endmill({ guid: "o", type: "probe" })
  ] });
  add("inch library", { data: [endmill({ unit: "inches", description: "1/4 in upcut" }, { DC: 0.25, SFDM: 0.25, LCF: 0.75, OAL: 2.5, TP: 0.05 })] });
  add("inch thread mill", { data: [endmill({ unit: "Inch", type: "thread mill" }, { DC: 0.3, TP: 0.0625, NT: 1, "shoulder-length": 0.5 })] }, "alu");
  add("odd values", { data: [
    endmill({ guid: "" , "product-id": "" }),
    endmill({ guid: 0, "product-id": 77, description: 12345 }),
    endmill({ guid: ["x", 1], description: { a: 1 }, GRADE: "AlCrN" }),
    endmill({ guid: null, "product-id": null, description: "   " }, { DC: 2.123456789 }),
    endmill({ description: null, type: ["flat end mill"] }),
    endmill({ BMC: "HSS", description: "HSS-Fräser DLC" }),
    endmill({}, { DC: 0 }), endmill({}, { DC: -1 }), endmill({}, { DC: "6" }), endmill({ geometry: null }), endmill({ geometry: [] }),
    endmill({}, { NOF: 2.5, SFDM: null, LCF: "x", OAL: true }),
    endmill({ unit: 25.4 }),
    null, 5, "end mill", [], { type: "flat end mill" }
  ] });
  add("presets odd", { data: [
    endmill({ "start-values": { presets: [] } }),
    endmill({ "start-values": { presets: [null, { name: "Holz", n: 0, v_f: 0 }] } }),
    endmill({ "start-values": { presets: [{ name: 5, n: "18000", v_f: 1000 }, { name: "Stahl", n: 5000.5, v_f: 100.5, v_f_plunge: 0, "use-stepdown": 1, stepdown: 0.25 }] } }, {}),
    endmill({ "start-values": { presets: { 0: { name: "x" } } } }),
    endmill({ "start-values": "presets" }),
    endmill({ "start-values": { presets: [{ name: "FR4 Platine", n: 30000, v_f: 400 }, { name: "fr-4 pcb", n: 31000, v_f: 500 }] } }),
    endmill({ "start-values": { presets: Array.from({ length: 30 }, (_, i) => ({ name: "Preset with a rather long name number " + i + " ÄÖÜ", n: 10000 + i, v_f: 1000 + i })) } })
  ] }, "pcb");
  add("names and notes cut", { data: [endmill({ "product-link": "https://example.com/" + "x".repeat(600), description: "  Fräser mit Leerzeichen  " })] });
  add("coatings in text", { data: [
    endmill({ guid: "1", description: "Z3 TiN beschichtet" }), endmill({ guid: "2", description: "xTiAlNx" }), endmill({ guid: "3", description: "ALTIN" }),
    endmill({ guid: "4", description: "zrn_coat" }), endmill({ guid: "5", description: "Typ CrN/DLC" }), endmill({ guid: "6", description: "", GRADE: "dlc" })
  ] });
  add("own-property only", { data: [endmill({ type: "constructor" }), endmill({ type: "toString" }), endmill({ type: "__proto__" }), endmill({ type: "hasOwnProperty" })] });
  add("not a library", { tools: [] });
  add("data not a list", { data: { a: endmill() } });
  add("only holders", { data: [endmill({ type: "holder" }), endmill({ type: "probe" })] });
  add("type not a text but a geometry", { data: [{ type: 5, geometry: { DC: 3 } }, endmill()] });
  add("plain list", [endmill()]);
  add("no geometry anywhere", { data: [{ type: "flat end mill" }, { type: "drill", geometry: null }] });
  add("limit cases", { data: [
    endmill({ guid: "1", type: "drill bit" }),
    endmill({ guid: "2", type: "thread mill" }, { TP: 1 }),
    endmill({ guid: "3", type: "thread mill", shaft: { segments: [{ "lower-diameter": 8 }] } }, { DC: 6, NT: 1 }),
    endmill({ guid: "4", "product-id": [] }),
    endmill({ guid: "5", "start-values": { presets: [{ name: "Holz", n: 15000, v_f: 1500 }, { name: "FR-4 Platte", n: 30000, v_f: 300 }] } })
  ] }, "pcb");

  // "constructor" & Co. sind keine Werkzeugarten (früher fand die Liste eine eingebaute Funktion)
  assert.equal(fusionToTools({ data: [endmill({ type: "constructor" })] }).skipped, 1);
  assert.ok(cases.length >= 25, "cases: " + cases.length);
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/fusionToolsRust.test.ts after a wanted change");
});
