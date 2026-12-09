/**
 * MATERIAL-VORLAGEN FÜR DEN LASER (Laser-Bibliothek → „Vorlagen“)
 *
 * Startwerte je Material, Dicke und Arbeit (schneiden / gravieren) für einen Bezugs-Laser:
 * Diode 10 W (optische Leistung), CO2 50 W und Faserlaser 30 W (gütegeschaltet, Galvo – Metall markieren/gravieren).
 * Für den eigenen Laser wird umgerechnet:
 *  - schneiden: gleiche Leistung %, Geschwindigkeit im Verhältnis der Watt (gleiche Energie pro mm);
 *    wird es langsamer als sinnvoll, gibt es stattdessen mehr Durchgänge
 *  - gravieren: gleiche Geschwindigkeit, Leistung % im umgekehrten Verhältnis der Watt;
 *    reicht 100 % nicht, wird langsamer graviert
 * Bewusst vorsichtige Richtwerte aus üblichen Tabellen – immer erst mit dem Material-Testraster prüfen.
 */

export type LaserKind = "diode" | "co2" | "fiber";
export const LASER_KINDS: LaserKind[] = ["diode", "co2", "fiber"];
export type PresetOp = "cut" | "engrave";

/** [Leistung %, Geschwindigkeit mm/min, Durchgänge] am Bezugs-Laser; fehlt = für diese Laserart nicht geeignet */
type Val = [number, number, number];

export interface LaserPreset {
  id: string;
  mat: string;        // Schlüssel für llib.mat.<mat>
  thick: number;      // mm, 0 = Gravur ohne Dicke
  op: PresetOp;
  diode?: Val;
  co2?: Val;
  fiber?: Val;
  note?: string;      // i18n-Schlüssel für einen Hinweis (z. B. nur dunkles Acryl)
}

export const REF_WATT: Record<LaserKind, number> = { diode: 10, co2: 50, fiber: 30 };
/** Üblicher Linienabstand beim Gravieren (mm) */
export const LINE_INTERVAL: Record<LaserKind, number> = { diode: 0.08, co2: 0.1, fiber: 0.03 };
/** mehr Durchgänge als so viele: zu schwach für diese Arbeit */
export const MAX_PASSES = 6;

export const PRESETS: LaserPreset[] = [
  { id: "ply3c", mat: "plywood", thick: 3, op: "cut", diode: [100, 300, 1], co2: [60, 900, 1] },
  { id: "ply4c", mat: "plywood", thick: 4, op: "cut", diode: [100, 300, 2], co2: [65, 720, 1] },
  { id: "ply6c", mat: "plywood", thick: 6, op: "cut", diode: [100, 200, 3], co2: [75, 480, 1] },
  { id: "plye", mat: "plywood", thick: 0, op: "engrave", diode: [40, 3000, 1], co2: [25, 18000, 1] },
  { id: "hw3c", mat: "hardwood", thick: 3, op: "cut", diode: [100, 200, 2], co2: [70, 600, 1] },
  { id: "hwe", mat: "hardwood", thick: 0, op: "engrave", diode: [50, 2500, 1], co2: [30, 15000, 1] },
  { id: "mdf3c", mat: "mdf", thick: 3, op: "cut", diode: [100, 200, 2], co2: [65, 720, 1] },
  { id: "mdfe", mat: "mdf", thick: 0, op: "engrave", diode: [35, 3000, 1], co2: [25, 15000, 1] },
  { id: "acr3c", mat: "acrylic", thick: 3, op: "cut", diode: [100, 120, 3], co2: [65, 900, 1], note: "llib.pre.noteAcryl" },
  { id: "acre", mat: "acrylic", thick: 0, op: "engrave", diode: [60, 2000, 1], co2: [20, 18000, 1], note: "llib.pre.noteAcryl" },
  { id: "card2c", mat: "cardboard", thick: 2, op: "cut", diode: [100, 900, 1], co2: [25, 1800, 1] },
  { id: "pap0c", mat: "paper", thick: 0.2, op: "cut", diode: [30, 1500, 1], co2: [10, 3000, 1] },
  { id: "lea2c", mat: "leather", thick: 2, op: "cut", diode: [100, 400, 2], co2: [60, 900, 1], note: "llib.pre.noteLeather" },
  { id: "leae", mat: "leather", thick: 0, op: "engrave", diode: [30, 3000, 1], co2: [20, 12000, 1], note: "llib.pre.noteLeather" },
  { id: "cork3c", mat: "cork", thick: 3, op: "cut", diode: [100, 600, 1], co2: [30, 1500, 1] },
  { id: "felt3c", mat: "felt", thick: 3, op: "cut", diode: [100, 600, 1], co2: [30, 1800, 1] },
  { id: "slatee", mat: "slate", thick: 0, op: "engrave", diode: [80, 2000, 1], co2: [30, 12000, 1], fiber: [40, 60000, 1] },
  { id: "glasse", mat: "glass", thick: 0, op: "engrave", co2: [30, 6000, 1], note: "llib.pre.noteGlass" },
  { id: "anoe", mat: "anodized", thick: 0, op: "engrave", diode: [60, 3000, 1], co2: [40, 12000, 1], fiber: [25, 120000, 1] },
  // Faserlaser (Metall): Werte für 30 W, Frequenz siehe Hinweis
  { id: "sse", mat: "stainless", thick: 0, op: "engrave", fiber: [60, 60000, 1], note: "llib.pre.noteFiber" },
  { id: "ssd", mat: "stainlessDeep", thick: 0, op: "engrave", fiber: [100, 30000, 5], note: "llib.pre.noteFiberDeep" },
  { id: "ste", mat: "mildsteel", thick: 0, op: "engrave", fiber: [70, 60000, 1], note: "llib.pre.noteFiber" },
  { id: "ale", mat: "aluminium", thick: 0, op: "engrave", fiber: [80, 60000, 1], note: "llib.pre.noteFiber" },
  { id: "bre", mat: "brass", thick: 0, op: "engrave", fiber: [80, 48000, 1], note: "llib.pre.noteFiber" },
  { id: "cue", mat: "copper", thick: 0, op: "engrave", fiber: [100, 30000, 2], note: "llib.pre.noteFiber" },
  { id: "tie", mat: "titanium", thick: 0, op: "engrave", fiber: [40, 60000, 1], note: "llib.pre.noteFiber" },
  { id: "abse", mat: "abs", thick: 0, op: "engrave", fiber: [30, 90000, 1], note: "llib.pre.noteFiberPlastic" }
];

export interface PresetValues { power: number; speed: number; passes: number; weak: boolean }

// Startwerte einer Vorlage für den eigenen Laser (Leistung, Tempo, Durchgänge) rechnet nur Rust (src-tauri/src/rules.rs,
// presetValues; laserPresetDialog.ts fragt es).
