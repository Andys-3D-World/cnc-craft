/**
 * ZAHNRAD-GENERATOR: DIE RECHNUNG EINES LAUFS – nur Zahlen, keine Texte
 *
 * Teile (Fläche um die eigene Mitte + Lage in der Vorschau), kleinste Zahnlücke und alle Maße, die das Fenster für
 * Info, Hinweise und Teilenamen braucht. Gerechnet nur in Rust: build() in src-tauri/src/geargen.rs (Test:
 * tests/gearRust.test.ts, fixtures/gear-cases.json.gz); gearGen.ts macht aus den Zahlen die Texte. Hier nur die Typen.
 */
import type { MultiPolygon } from "polygon-clipping";
import { type GearOptions, type XY } from "./gear.ts";
import { type BeltProfile } from "./drives.ts";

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
