// Gear generator: the numbers come only from Rust (build in src-tauri/src/geargen.rs, here the WebAssembly build) – parts
// (area and place), smallest tooth gap and every size, key, warning and flag the window turns into its texts: spur gears
// with every bore (round, key after DIN 6885 or own sizes, D shaft), lightening holes, profile shift, pointed teeth and a
// mating gear; racks with pinion; belt pulleys in four profiles with flanges; chain sprockets for ten chains.
// Pinned in fixtures/gear-cases.json.gz while TypeScript did it too and both were the same.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test geargen
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { BeltProfile } from "./rustGen.ts";
import type { GearOptions } from "../src/gear.ts";
interface GearGenOptions extends GearOptions { kind: "spur" | "rack" | "pulley" | "sprocket"; rackBack: number; belt: BeltProfile; flanges: boolean; chain: string }
import { near, rust } from "./rustGen.ts";
// the belt and chain tables are Rust data (geargen.rs, command table "drives"; they were src/drives.ts)
const { belts: BELTS, beltProfiles: BELT_PROFILES, chains: CHAINS } = rust<{ belts: Record<BeltProfile, { pitch: number; pld2: number; depth: number; wTop: number; wBot: number; r: number }>; beltProfiles: BeltProfile[]; chains: { id: string; p: number; d1: number }[] }>("table", { name: "drives" });
import { rustNow } from "../src/wasm/rustNow.ts";
/** what the dialog gets from Rust (an error as { err }) */
const gearFacts = (o: GearGenOptions) => rustNow<any>("gear_check", { o });

const file = new URL("./fixtures/gear-cases.json.gz", import.meta.url);
type Opts = GearGenOptions;
const DEF: Opts = { kind: "spur", teeth: 20, module: 2, pressureAngle: 20, backlash: 0.1, shift: 0, bore: "round", boreD: 8,
  keyAuto: true, keyW: 3, keyDepth: 1.4, flat: 4.5, holes: 0, pair: false, teeth2: 40, rackBack: 6, belt: "gt2", flanges: false, chain: "08B" };

test("gear generator: pinned result for Rust (gear-cases.json.gz)", () => {
  const cases: { name: string; o: Opts; want: unknown }[] = [];
  const add = (name: string, more: Partial<Opts>) => {
    const o = { ...DEF, ...more };
    let want: unknown;
    want = JSON.parse(JSON.stringify(gearFacts(o)));
    cases.push({ name, o, want });
  };
  add("default spur", {});
  for (const bore of ["none", "round", "key", "dflat"] as const) for (const holes of [0, 5]) add(`spur bore ${bore} holes ${holes}`, { bore, holes, boreD: 12 });
  add("key own sizes", { bore: "key", keyAuto: false, keyW: 2.5, keyDepth: 1.1, boreD: 10 });
  add("key outside DIN", { bore: "key", boreD: 4 });
  add("key too narrow", { bore: "key", keyAuto: false, keyW: 0, boreD: 10 });
  add("key wider than the bore", { bore: "key", keyAuto: false, keyW: 9, keyDepth: 2, boreD: 10 });
  add("D shaft deep flat", { bore: "dflat", boreD: 5, flat: 1 });
  add("D shaft no flat", { bore: "dflat", boreD: 5, flat: 9 });
  add("pair", { pair: true, teeth2: 31, holes: 6, boreD: 10 });
  add("pair with shift", { pair: true, teeth2: 12, shift: 0.4, teeth: 9 });
  add("few teeth, undercut", { teeth: 6, module: 1.5 });
  add("pointed teeth", { teeth: 8, shift: 1.2, module: 3 });
  add("big wheel", { teeth: 120, module: 1, holes: 8, boreD: 20, bore: "key" });
  add("fine module", { teeth: 40, module: 0.5, pressureAngle: 14.5, backlash: 0 });
  add("negative shift", { teeth: 30, shift: -0.5, pressureAngle: 25 });
  add("huge bore", { boreD: 45, holes: 6 });
  add("holes no room", { teeth: 12, holes: 4 });
  for (const back of [1, 6]) add(`rack back ${back}`, { kind: "rack", teeth: 10, rackBack: back });
  add("rack with pinion", { kind: "rack", teeth: 12, pair: true, teeth2: 15, holes: 5, bore: "key", boreD: 8 });
  add("rack odd pinion", { kind: "rack", teeth: 7, pair: true, teeth2: 23, module: 1.25, bore: "dflat", boreD: 5 });
  add("rack few teeth", { kind: "rack", teeth: 2 });
  add("rack thin back", { kind: "rack", teeth: 6, rackBack: 0.7 });
  add("rack pinion other angle", { kind: "rack", teeth: 8, pair: true, teeth2: 8, pressureAngle: 14.5, backlash: 0.3, module: 1 });
  for (const belt of BELT_PROFILES) add(`pulley ${belt}`, { kind: "pulley", belt, teeth: 20, bore: "round", boreD: 5 });
  add("pulley flanges and holes", { kind: "pulley", belt: "htd5m", teeth: 40, flanges: true, holes: 5, boreD: 8, bore: "key" });
  add("pulley small", { kind: "pulley", belt: "gt2", teeth: 5, flanges: true });
  add("pulley unknown belt", { kind: "pulley", belt: "xl" as BeltProfile });
  for (const c of CHAINS) add(`sprocket ${c.id}`, { kind: "sprocket", chain: c.id, teeth: 13, boreD: 8 });
  add("sprocket big with holes", { kind: "sprocket", chain: "08B", teeth: 36, holes: 6, boreD: 15, bore: "key" });
  add("sprocket unknown chain", { kind: "sprocket", chain: "99X", teeth: 9 });
  add("sprocket D shaft", { kind: "sprocket", chain: "06B", teeth: 11, bore: "dflat", boreD: 6, flat: 5 });
  // what the texts are made of: key info, bore too close, no room for holes, small pinion
  add("spur pair with key", { pair: true, teeth2: 25, bore: "key", boreD: 12 });
  add("spur key own sizes no DIN", { bore: "key", keyAuto: true, boreD: 300, teeth: 200, module: 2 });
  add("rack pinion bore too close", { kind: "rack", teeth: 8, pair: true, teeth2: 9, bore: "round", boreD: 14 });
  add("rack pinion no room for holes", { kind: "rack", teeth: 8, pair: true, teeth2: 10, holes: 6, boreD: 6 });
  add("rack pinion key outside DIN", { kind: "rack", teeth: 8, pair: true, teeth2: 20, bore: "key", boreD: 200 });
  add("pulley bore too close", { kind: "pulley", belt: "gt2", teeth: 12, bore: "round", boreD: 7 });
  add("pulley key and holes", { kind: "pulley", belt: "htd3m", teeth: 60, bore: "key", boreD: 10, holes: 4 });
  add("pulley holes no room", { kind: "pulley", belt: "gt2", teeth: 16, holes: 5, boreD: 5 });
  add("sprocket bore too close", { kind: "sprocket", chain: "08B", teeth: 9, bore: "round", boreD: 30 });
  add("sprocket holes no room", { kind: "sprocket", chain: "06B", teeth: 10, holes: 6 });
  add("sprocket key", { kind: "sprocket", chain: "10B", teeth: 21, bore: "key", boreD: 20 });
  // limit cases (from fault checks): the bore just inside the 1 mm margin, no bore on a tiny pinion, exactly 3 holes
  // without room, a pinion big enough for holes
  add("rack pinion bore just too close", { kind: "rack", teeth: 8, pair: true, teeth2: 10, bore: "round", boreD: 14 });
  add("rack pinion bore just fine", { kind: "rack", teeth: 8, pair: true, teeth2: 10, bore: "round", boreD: 12.9 });
  add("tiny rack pinion without bore", { kind: "rack", teeth: 8, pair: true, teeth2: 6, module: 0.5, bore: "none" });
  const pulleyRim = (belt: BeltProfile, z: number) => gearFacts({ ...DEF, kind: "pulley", belt, teeth: z, bore: "none" }).pulley.od / 2 - BELTS[belt].depth;
  add("pulley bore just too close", { kind: "pulley", belt: "gt2", teeth: 30, bore: "round", boreD: 2 * (pulleyRim("gt2", 30) - 0.5) });
  add("pulley bore just fine", { kind: "pulley", belt: "gt2", teeth: 30, bore: "round", boreD: 2 * (pulleyRim("gt2", 30) - 1.2) });
  const ch = CHAINS.find(c => c.id === "08B")!;
  add("sprocket bore just too close", { kind: "sprocket", chain: "08B", teeth: 15, bore: "round", boreD: gearFacts({ ...DEF, kind: "sprocket", chain: ch.id, teeth: 15, bore: "none" }).sprocket.df - 1 });
  add("sprocket three holes no room", { kind: "sprocket", chain: "06B", teeth: 9, holes: 3 });
  add("pulley three holes no room", { kind: "pulley", belt: "gt2", teeth: 14, holes: 3 });
  add("rack big pinion with holes", { kind: "rack", teeth: 20, pair: true, teeth2: 40, holes: 5, boreD: 8 });
  assert.ok(cases.length >= 40 && cases.some(c => (c.want as { err?: string }).err));
  // every flag and every kind of number is covered at least once
  const has = (f: (w: any) => boolean) => cases.some(c => !(c.want as any).err && f(c.want));
  for (const [what, f] of [["key", (w: any) => !!w.key], ["bore too close", (w: any) => w.boreTooClose], ["holes missing", (w: any) => w.holesMissing],
    ["spur pair", (w: any) => w.spur?.dims.length === 2], ["spur warnings", (w: any) => w.spur?.warnings.length > 0], ["rack without pinion", (w: any) => w.rack && !w.rack.pinion],
    ["pinion under 17", (w: any) => w.rack?.pinion?.z < 17], ["bore just inside the margin", (w: any) => w.boreTooClose && w.pulley], ["pulley", (w: any) => !!w.pulley], ["sprocket", (w: any) => !!w.sprocket]] as const)
    assert.ok(has(f), what);
  const text = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(text, { level: 9 }));
  near(JSON.parse(text), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture (after a wanted change: UPDATE_FIXTURES=1 npm test)");
});
