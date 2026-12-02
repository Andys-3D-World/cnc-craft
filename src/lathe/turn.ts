/**
 * DREHEN – reine Rechnung (Tests: tests/lathe.test.ts)
 *
 * Koordinaten: z entlang der Drehachse (0 = Planfläche des fertigen Teils, negativ = zum Futter), r = Radius.
 * Gerechnet wird in Rust (src-tauri/src/lathe.rs): Kontur als Höhenlinie über z, Werkzeugform, dilate und sweep. Hier
 * stehen nur die Typen, die Werkzeugform für das Fenster (shapeOf, refDz) und die Vorgaben.
 */
export interface LatheTool {
  id: string; num: number; name: string;
  type: "turn" | "groove" | "drill";
  hand: "R" | "L" | "N";   // R: schneidet zum Futter hin, L: vom Futter weg, N: neutral
  nose: number;            // Schneidenradius (mm)
  kappa: number;           // Einstellwinkel der Hauptschneide (Grad)
  eps: number;             // Spitzenwinkel der Platte (Grad)
  width: number;           // Stechbreite (mm)
  dia: number;             // Bohrer-Ø
  ap: number;              // Zustellung je Seite (mm); Stechen/Bohren: Spanbruch-Schritt
  feed: number;            // mm je Umdrehung
  vcPct: number;           // Schnittgeschwindigkeit in % der Werkstoff-Vorgabe
}
export type OpKind = "face" | "rough" | "finish" | "drill" | "groove" | "part";
export interface LatheOp { kind: OpKind; on: boolean; tool: string; z?: number; width?: number; d?: number; depth?: number }
export interface LatheJob {
  stockD: number;     // Rohteil-Ø
  faceAllow: number;  // Rohteil steht so weit vor der Planfläche
  stickOut: number;   // Länge von der Planfläche des fertigen Teils bis zum Futter
  margin: number;     // Abstand zum Futter, den keine Schneide unterschreitet
  allowX: number; allowZ: number; // Schlichtaufmaß (X je Seite)
  vc: number;         // Schnittgeschwindigkeit des Werkstoffs (m/min)
  maxRpm: number;
  safeX: number; safeZ: number;   // Freifahren: über dem Rohteil / vor der Planfläche
  clear: number;      // kleiner Sicherheitsabstand
  tailOn: boolean; tailD: number; tailZ: number; // Reitstock/Spitze: Ø und vorderste Stelle
  ops: LatheOp[];
}
export interface Pt { z: number; r: number }
export interface Move { rapid: boolean; z: number; r: number; feed: number; op: number } // programmierte Punkte
export interface OpRun { op: LatheOp; tool: LatheTool; rpm: number; moves: Move[]; passes: number; rpms: number[] }
export interface LatheIssue { code: string; op: number; v?: number; hard: boolean }

// ---------------- Raster ----------------
export interface Grid { z0: number; h: number; n: number }

// ---------------- Werkzeugform ----------------
export interface Shape { flat: number; nose: number; aL: number; aR: number } // aL/aR: Kantenwinkel links/rechts (Grad, 90 = senkrecht)
export function shapeOf(t: LatheTool): Shape {
  if (t.type === "groove") return { flat: t.width / 2, nose: 0, aL: 90, aR: 90 };
  if (t.type === "drill") return { flat: t.dia / 2, nose: 0, aL: 90, aR: 90 };
  const main = Math.min(90, t.kappa), back = Math.max(1, Math.min(90, 180 - t.kappa - t.eps));
  if (t.hand === "N") { const a = Math.min(90, (180 - t.eps) / 2); return { flat: 0, nose: t.nose, aL: a, aR: a }; }
  return t.hand === "R" ? { flat: 0, nose: t.nose, aL: main, aR: back } : { flat: 0, nose: t.nose, aL: back, aR: main };
}
/** Abstand der programmierten Spitze von der Mitte des Schneidenradius */
export function refDz(t: LatheTool): number {
  if (t.type === "groove") return -t.width / 2;
  if (t.type === "drill") return 0;
  return t.hand === "R" ? -t.nose : t.hand === "L" ? t.nose : 0;
}

// Raster, Werkzeugkante, dilate, sweep und simplify rechnet nur Rust (src-tauri/src/lathe.rs; Tests über tests/camParts.ts)

/** Drehzahl aus Schnittgeschwindigkeit, begrenzt */
export const rpmFor = (vc: number, d: number, max: number) => Math.max(1, Math.round(Math.min(max, vc * 1000 / (Math.PI * Math.max(0.5, d)))));

export interface LathePlan { runs: OpRun[]; issues: LatheIssue[]; grid: Grid; profile: Float64Array; stock: Float64Array; left: Float64Array; seconds: number; partLen: number }

export interface PlanInput { job: LatheJob; tools: LatheTool[]; profile: Pt[][] } // Kontur: rechtes Ende bei z = 0

// ---------------- G-Code ----------------
export interface LatheOut { xMode: "radius" | "dia" | "g8" | "g7"; xSign: 1 | -1; spindle: "auto" | "m8" | "hand"; dir: "M3" | "M4" }
export interface LatheText { (key: string, v?: Record<string, string | number>): string } // fertiger Kommentar ohne Klammern
// ---------------- Vorgaben ----------------
export const DEFAULT_LATHE_TOOLS: LatheTool[] = [
  { id: "l1", num: 1, name: "CCMT 80 R0.4", type: "turn", hand: "R", nose: 0.4, kappa: 95, eps: 80, width: 0, dia: 0, ap: 0.5, feed: 0.1, vcPct: 100 },
  { id: "l2", num: 2, name: "VCMT 35 R0.2", type: "turn", hand: "R", nose: 0.2, kappa: 93, eps: 35, width: 0, dia: 0, ap: 0.2, feed: 0.05, vcPct: 120 },
  { id: "l3", num: 3, name: "MGMN 2 mm", type: "groove", hand: "N", nose: 0, kappa: 90, eps: 0, width: 2, dia: 0, ap: 0.8, feed: 0.03, vcPct: 40 },
  { id: "l4", num: 4, name: "HSS 5 mm", type: "drill", hand: "N", nose: 0, kappa: 90, eps: 0, width: 0, dia: 5, ap: 2, feed: 0.05, vcPct: 25 },
];
/** vorsichtige Schnittgeschwindigkeiten (m/min) für Wendeplatten auf kleinen Drehbänken */
export const LATHE_MATERIALS: { id: string; vc: number; kc: number }[] = [
  { id: "alu", vc: 150, kc: 800 }, { id: "brass", vc: 120, kc: 900 }, { id: "steel", vc: 90, kc: 2000 }, { id: "stainless", vc: 60, kc: 2400 }, { id: "plastic", vc: 150, kc: 300 },
];
/** benötigte Leistung in W (Schruppen) */
export const powerW = (vc: number, ap: number, f: number, kc: number) => vc * ap * f * kc / 60;
