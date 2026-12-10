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
 *
 * Die Werte selbst (Vorlagen, Bezugs-Watt, Linienabstand) stehen in Rust: src-wasm/laserpresets.rs. Hier nur die Typen und das
 * einmalige Holen (nicht beim Laden der Datei: dann ist das WebAssembly noch nicht da).
 */
import { rustOnly } from "./wasm/rustNow.ts";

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

export interface PresetValues { power: number; speed: number; passes: number; weak: boolean }

interface LaserTable { kinds: LaserKind[]; refWatt: Record<LaserKind, number>; lineInterval: Record<LaserKind, number>; presets: LaserPreset[] }
let table: LaserTable | null = null;
const laser = (): LaserTable => table ??= rustOnly<LaserTable>("table", { name: "laserPresets" }, "laserPresets");
/** Bezugs-Laser: Watt je Laserart */
export const refWatt = (): Record<LaserKind, number> => laser().refWatt;
/** Üblicher Linienabstand beim Gravieren (mm) */
export const lineInterval = (): Record<LaserKind, number> => laser().lineInterval;
/** Alle Vorlagen */
export const laserPresets = (): LaserPreset[] => laser().presets;

// Startwerte einer Vorlage für den eigenen Laser (Leistung, Tempo, Durchgänge) rechnet nur Rust (src-tauri/src/rules.rs,
// presetValues; laserPresetDialog.ts fragt es).
