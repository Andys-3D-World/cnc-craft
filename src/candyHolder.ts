/**
 * PRALINEN-HALTER: kleine Schichten-Anhänger aus Holz für Pralinen oder Schokolade (Fenster: editor/candyHolderGen.ts)
 *
 * Aufbau von vorn nach hinten: Front (Form mit Motiv/Gravur und Fenster), Mittelschichten (Tasche für die Füllung, ihre Anzahl
 * folgt aus Fülltiefe und Materialstärke), Rückwand (geschlossen). Das Aufhänge-Loch geht durch alle Schichten.
 *
 * Haltesteg (Variante): Die Tasche ist um die Steghöhe nach unten länger als das Fenster in der Front. Die Füllung passt durch
 * das Fenster, rutscht nach unten hinter den stehen gebliebenen Rand der Front und kann vorn nicht mehr herausfallen.
 *
 * Zweite Bauart „Faltstreifen“ (flex): ein einziger Streifen aus Vorderseite, Biegezone, Boden, Biegezone, Rückseite. Er wird zu einem
 * Zelt gefaltet und oben mit dem Band durch beide Löcher zugebunden; zum Nachfüllen Band aufmachen. Die Seiten sind offen, zwei
 * aufgeleimte Seitenstege halten kleine Süßigkeiten. Das Muster der Biegezonen kommt aus livingHinge.ts.
 *
 * Die Formen kommen aus ornament.ts. Alle Prüfungen messen an der echten Kontur, nicht am umgebenden Rechteck.
 * Nur Geometrie, ohne Oberfläche (Tests: `npm test`). Alles in mm, Y nach oben.
 */
import { rustNow } from "./wasm/rustNow.ts";
import type { MultiPolygon } from "polygon-clipping";
import { type ScoreLine, type XY } from "./nameConnect.ts";
import type { OrnamentDeco, OrnamentHanger, OrnamentShape, OrnamentTopper } from "./ornament.ts";
import type { Theme } from "./themes.ts";

export type CandyFill = "round" | "rect";
export type CandyInner = "engrave" | "score";
export type CandyBuild = "flex" | "layers";
export const CANDY_BUILDS: CandyBuild[] = ["flex", "layers"];
export const CANDY_HANGERS: OrnamentHanger[] = ["hole", "ring", "none"];
export const CANDY_INNERS: CandyInner[] = ["engrave", "score"];
export const CANDY_MAX_COUNT = 6;
export const CANDY_MAX_MIDDLE = 30;

export interface CandyOptions {
  build: CandyBuild;
  bandLen: number;      // Faltstreifen: Länge einer Biegezone
  shape: OrnamentShape;
  points: number;       // Zacken beim Stern
  topper: OrnamentTopper;
  deco: OrnamentDeco;   // kleine Motive auf der Front (graviert)
  size: number;         // Höhe der Form
  thickness: number;    // Materialstärke
  fill: CandyFill;
  diameter: number;     // runde Praline
  fillW: number;        // Riegel: Breite
  fillH: number;        // Riegel: Höhe
  depth: number;        // Fülltiefe
  clearance: number;    // Spiel: kommt einmal auf jedes Maß
  count: number;        // Anzahl Öffnungen
  bar: boolean;         // Haltesteg
  barH: number;         // Höhe des Stegs
  hanger: OrnamentHanger;
  holeD: number;
  inner: CandyInner;
  textSize: number;     // Schrift in % des freien Felds
  router: boolean;      // Fräse: Innenecken brauchen den Radius des Fräsers
}

export interface CandySettings extends CandyOptions { theme: Theme; text: string; line2: string; font: string; bold: boolean }

export const CANDY_DEFAULTS: CandySettings = { build: "flex", bandLen: 14, theme: "christmas", shape: "ball", points: 5, topper: "none", deco: "none", size: 90, thickness: 3, fill: "round", diameter: 30,
  fillW: 40, fillH: 20, depth: 9, clearance: 0.5, count: 1, bar: false, barH: 6, hanger: "hole", holeD: 4, inner: "engrave", textSize: 100, router: false,
  text: "", line2: "", font: "Pacifico", bold: false };

let warned = false;
/**
 * Einstellungen prüfen (können aus einer fremden Projektdatei stammen): Grenzen und Listen prüft nur Rust (candy_settings in
 * candyholder.rs). Ohne brauchbare Antwort gelten die Start-Werte.
 */
export function candySettings(raw: any): CandySettings {
  let r: CandySettings | null = null;
  try { r = rustNow<CandySettings>("candy_parts", { op: "settings", raw: raw ?? null }); } catch { r = null; } // z. B. Kreis im Objekt
  if (r && typeof r === "object" && typeof r.shape === "string" && Number.isFinite(r.size)) return r;
  if (!warned) { warned = true; console.warn("candySettings: no usable answer from Rust (WebAssembly)"); }
  return { ...CANDY_DEFAULTS };
}

// ---------- Abstände: eine Öffnung ist ein abgerundetes Rechteck = „Kern“ (Rechteck, auch zu Strecke/Punkt entartet) + Radius ----------
export interface Cell { cx: number; cy: number; hw: number; hh: number; r: number }

export interface CandyLayout { cols: number; rows: number; pockets: Cell[]; gap: number; wall: number; textBox: TextBox | null }
export interface TextBox { x0: number; y0: number; x1: number; y1: number }

// ---------- Ergebnis ----------
export interface CandyMsg { level: "error" | "warn"; key: string; vars?: Record<string, string | number> }
export interface CandyPart { kind: "front" | "middle" | "back" | "strip" | "sideBar"; index: number; cut: MultiPolygon; engrave: MultiPolygon; lines: ScoreLine[]; slits?: ScoreLine[] }

/** Faltstreifen: Maße und das gefaltete Profil (Mittellinie von der Bodenmitte bis zur Spitze; X = Tiefe, Y = Höhe) */
export interface FlexInfo { width: number; innerW: number; floor: number; band: number; panel: number; length: number; angle: number; height: number; profile: XY[]; sweet: XY[]; sweetGap: number }

export interface CandyResult {
  parts: CandyPart[];
  middle: number;       // Anzahl Mittelschichten
  total: number;        // Dicke des fertigen Stapels (mm)
  layout: CandyLayout;
  outline: MultiPolygon;
  windows: Cell[];
  sweets: MultiPolygon; // zum Anzeigen in der Vorschau
  holeAt?: XY; holeR: number;
  w: number; h: number;
  flex?: FlexInfo;
  msgs: CandyMsg[];
  ok: boolean;          // keine Fehler
}

/** Kleinste Höhe (auf 5 mm gerundet), mit der die Öffnungen passen; null = auch sehr groß nicht. Rechnet nur Rust
 * (candyholder.rs, sofort in der WebAssembly-Datei) – dafür wird der ganze Halter mehrmals gebaut */
export function suggestSize(o: CandyOptions): number | null {
  const r = rustNow<{ size: number | null }>("candy_suggest", { o });
  if (!r || !("size" in r)) throw new Error("candy_suggest: Rust (WebAssembly) is not available");
  return r.size;
}
