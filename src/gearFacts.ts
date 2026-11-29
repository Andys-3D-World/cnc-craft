/**
 * ZAHNRAD-GENERATOR: DIE RECHNUNG EINES LAUFS – nur Zahlen, keine Texte
 *
 * Teile (Fläche um die eigene Mitte + Lage in der Vorschau), kleinste Zahnlücke und alle Maße, die das Fenster für
 * Info, Hinweise und Teilenamen braucht. Zwilling in Rust: build() in src-tauri/src/geargen.rs (Test:
 * tests/gearRust.test.ts, fixtures/gear-cases.json.gz). In der App rechnet Rust; gearGen.ts macht aus den Zahlen die
 * Texte. Geometrie: gear.ts (Stirnrad, Bohrung) und drives.ts (Zahnstange, Riemenscheibe, Kettenrad).
 */
import type { MultiPolygon } from "polygon-clipping";
import { gear, boreArea, circle, type GearOptions, type XY } from "./gear.ts";
import { rackOutline, rackPinion, pulleyOD, pulleyArea, sprocketDims, sprocketArea, finishWheel, BELTS, CHAINS, type BeltProfile } from "./drives.ts";

export type GearKind = "spur" | "rack" | "pulley" | "sprocket";
export interface GearGenOptions extends GearOptions { kind: GearKind; rackBack: number; belt: BeltProfile; flanges: boolean; chain: string }

export interface GearFacts {
  /** fertige Teile: Fläche um die eigene Mitte, Lage in der Vorschau (im Eingriff) */
  parts: { area: MultiPolygon; at: XY }[];
  /** kleinste Zahnlücke am Fuß (mm) – so dick darf ein Fräser höchstens sein */
  minGap: number;
  /** Passfedernut – nur, wenn das Fenster sie in der Info nennt */
  key?: { b: number; t2: number };
  /** Bohrung reicht bis an den Fuß der Zähne (Zahnstange mit Ritzel, Riemenscheibe, Kettenrad; beim Stirnrad in spur.warnings) */
  boreTooClose: boolean;
  /** Erleichterungslöcher gewünscht, aber kein Platz (wie oben) */
  holesMissing: boolean;
  spur?: { dims: { z: number; m: number; d: number; da: number; df: number; p: number }[]; centerDist: number; warnings: string[]; undercutX: number };
  rack?: { length: number; height: number; pinion?: { z: number; h: number } };
  pulley?: { od: number; d: number; z: number };
  sprocket?: { D: number; da: number; df: number; z: number };
}

/** Breite der Zahnlücke am Fuß eines Stirnrads mit den Grundwerten (20°, Spiel 0,1, ohne Verschiebung) – für die Fräser-Warnung beim Ritzel */
function rootGapGuess(o: GearGenOptions, m: number, z: number): number {
  return gear({ ...o, teeth: z, module: m, pressureAngle: 20, backlash: 0.1, shift: 0, pair: false, bore: "none", holes: 0 }).gears[0].rootGap;
}

export function gearFacts(o: GearGenOptions): GearFacts {
  if (o.kind === "spur") {
    const r = gear(o);
    return {
      parts: r.gears.map((g, i) => ({ area: g.area, at: r.mesh[i] })), minGap: Math.min(...r.gears.map(g => g.rootGap)),
      ...(r.key ? { key: { b: r.key.b, t2: r.key.t2 } } : {}), boreTooClose: false, holesMissing: false,
      spur: { dims: r.gears.map(g => ({ z: g.dims.z, m: g.dims.m, d: g.dims.d, da: g.dims.da, df: g.dims.df, p: g.dims.p })), centerDist: r.centerDist, warnings: r.warnings, undercutX: r.undercutX }
    };
  }
  const { area: bore, reach, key } = boreArea(o);
  const keyOf = () => (key ? { key: { b: key.b, t2: key.t2 } } : {});
  const tooClose = (rim: number) => reach > 0 && reach > rim - 1;
  const z = Math.max(o.kind === "pulley" ? 8 : 6, Math.round(o.teeth));
  if (o.kind === "rack") {
    const ro = { module: o.module, pressureAngle: o.pressureAngle, backlash: o.backlash, teeth: z, back: o.rackBack };
    const r = rackOutline(ro);
    const parts: GearFacts["parts"] = [{ area: [[r.pts]], at: [0, 0] }];
    if (!(o.pair && o.teeth2 >= 6)) return { parts, minGap: r.rootGap, boreTooClose: false, holesMissing: false, rack: { length: r.length, height: r.height } };
    const z2 = Math.round(o.teeth2), pin = rackPinion(ro, z2), rim = o.module * z2 / 2 - 1.25 * o.module;
    const w = finishWheel([[pin.pts]], bore, reach, rim, o.holes, o.module);
    parts.push({ area: w.area, at: pin.at });
    return {
      parts, minGap: Math.min(r.rootGap, rootGapGuess(o, o.module, z2)), ...keyOf(), boreTooClose: tooClose(rim),
      holesMissing: Math.round(o.holes) >= 3 && !w.holes, rack: { length: r.length, height: r.height, pinion: { z: z2, h: pin.at[1] } }
    };
  }
  if (o.kind === "pulley") {
    const b = BELTS[o.belt], od = pulleyOD(o.belt, z), rim = od / 2 - b.depth;
    const w = finishWheel(pulleyArea(o.belt, z), bore, reach, rim, o.holes, 1);
    const parts: GearFacts["parts"] = [{ area: w.area, at: [0, 0] }];
    // zwei Bordscheiben (2 mm über den Rillen), gleiche Bohrung, ohne Löcher
    if (o.flanges) for (let i = 0; i < 2; i++) {
      const disc: MultiPolygon = [[circle(0, 0, od / 2 + 2)]];
      parts.push({ area: finishWheel(disc, bore, reach, 0, 0, 1).area, at: [od + 8 + i * (od + 8), 0] });
    }
    return { parts, minGap: 2 * b.wBot, ...keyOf(), boreTooClose: tooClose(rim), holesMissing: Math.round(o.holes) >= 3 && !w.holes, pulley: { od, d: z * b.pitch / Math.PI, z } };
  }
  // Kettenrad
  const ch = CHAINS.find(c => c.id === o.chain) ?? CHAINS[0];
  const d = sprocketDims(ch.p, ch.d1, z);
  const w = finishWheel(sprocketArea(ch.p, ch.d1, z), bore, reach, d.df / 2, o.holes, ch.p / 4);
  return {
    parts: [{ area: w.area, at: [0, 0] }], minGap: 2 * d.ri, ...keyOf(), boreTooClose: tooClose(d.df / 2),
    holesMissing: Math.round(o.holes) >= 3 && !w.holes, sprocket: { D: d.D, da: d.da, df: d.df, z }
  };
}
