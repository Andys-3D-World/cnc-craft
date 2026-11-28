// Gear generator: TypeScript (src/gear.ts, src/drives.ts, put together like `build` in src/editor/gearGen.ts) and Rust
// (src-tauri/src/geargen.rs) must give the same parts – area and place – and the same smallest tooth gap: spur gears
// with every bore (round, key after DIN 6885 or own sizes, D shaft), lightening holes, profile shift, pointed teeth and a
// mating gear; racks with pinion; belt pulleys in four profiles with flanges; chain sprockets for ten chains.
// Pinned in fixtures/gear-cases.json.gz.
// After a wanted change:  UPDATE_FIXTURES=1 npm test  then  cd src-tauri && cargo test geargen
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { MultiPolygon } from "polygon-clipping";
import { gear, boreArea, circle, type GearOptions, type XY } from "../src/gear.ts";
import { rackOutline, rackPinion, pulleyOD, pulleyArea, sprocketDims, sprocketArea, finishWheel, BELTS, CHAINS, BELT_PROFILES, type BeltProfile } from "../src/drives.ts";

const file = new URL("./fixtures/gear-cases.json.gz", import.meta.url);
type Kind = "spur" | "rack" | "pulley" | "sprocket";
interface Opts extends GearOptions { kind: Kind; rackBack: number; belt: BeltProfile; flanges: boolean; chain: string }
const DEF: Opts = { kind: "spur", teeth: 20, module: 2, pressureAngle: 20, backlash: 0.1, shift: 0, bore: "round", boreD: 8,
  keyAuto: true, keyW: 3, keyDepth: 1.4, flat: 4.5, holes: 0, pair: false, teeth2: 40, rackBack: 6, belt: "gt2", flanges: false, chain: "08B" };

/** the geometry of build() in gearGen.ts (without the texts): what the window compares with Rust on placing */
function parts(o: Opts): { parts: { area: MultiPolygon; at: XY }[]; minGap: number } {
  if (o.kind === "spur") {
    const r = gear(o);
    return { parts: r.gears.map((g, i) => ({ area: g.area, at: r.mesh[i] })), minGap: Math.min(...r.gears.map(g => g.rootGap)) };
  }
  const { area: bore, reach } = boreArea(o);
  const z = Math.max(o.kind === "pulley" ? 8 : 6, Math.round(o.teeth));
  if (o.kind === "rack") {
    const ro = { module: o.module, pressureAngle: o.pressureAngle, backlash: o.backlash, teeth: z, back: o.rackBack };
    const r = rackOutline(ro);
    const ps: { area: MultiPolygon; at: XY }[] = [{ area: [[r.pts]], at: [0, 0] }];
    let minGap = r.rootGap;
    if (o.pair && o.teeth2 >= 6) {
      const z2 = Math.round(o.teeth2), pin = rackPinion(ro, z2);
      const w = finishWheel([[pin.pts]], bore, reach, o.module * z2 / 2 - 1.25 * o.module, o.holes, o.module);
      ps.push({ area: w.area, at: pin.at });
      minGap = Math.min(minGap, gear({ ...DEF, teeth: z2, module: o.module, pair: false, bore: "none", holes: 0 }).gears[0].rootGap);
    }
    return { parts: ps, minGap };
  }
  if (o.kind === "pulley") {
    const b = BELTS[o.belt], od = pulleyOD(o.belt, z), rim = od / 2 - b.depth;
    const w = finishWheel(pulleyArea(o.belt, z), bore, reach, rim, o.holes, 1);
    const ps: { area: MultiPolygon; at: XY }[] = [{ area: w.area, at: [0, 0] }];
    if (o.flanges) for (let i = 0; i < 2; i++) {
      const disc: MultiPolygon = [[circle(0, 0, od / 2 + 2)]];
      ps.push({ area: finishWheel(disc, bore, reach, 0, 0, 1).area, at: [od + 8 + i * (od + 8), 0] });
    }
    return { parts: ps, minGap: 2 * b.wBot };
  }
  const ch = CHAINS.find(c => c.id === o.chain) ?? CHAINS[0];
  const d = sprocketDims(ch.p, ch.d1, z);
  const w = finishWheel(sprocketArea(ch.p, ch.d1, z), bore, reach, d.df / 2, o.holes, ch.p / 4);
  return { parts: [{ area: w.area, at: [0, 0] }], minGap: 2 * d.ri };
}

test("gear generator: pinned result for Rust (gear-cases.json.gz)", () => {
  const cases: { name: string; o: Opts; want: unknown }[] = [];
  const add = (name: string, more: Partial<Opts>) => {
    const o = { ...DEF, ...more };
    let want: unknown;
    try { want = JSON.parse(JSON.stringify(parts(o))); } catch (e) { want = { err: e instanceof TypeError ? "TypeError" : String((e as Error).message) }; }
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
  assert.ok(cases.length >= 40 && cases.some(c => (c.want as { err?: string }).err));
  const text = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(text, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), text, "fixture differs – run UPDATE_FIXTURES=1 npm test after a wanted change");
});
