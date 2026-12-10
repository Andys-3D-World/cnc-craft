/**
 * DREHEN – reine Rechnung (Tests: tests/lathe.test.ts)
 *
 * Koordinaten: z entlang der Drehachse (0 = Planfläche des fertigen Teils, negativ = zum Futter), r = Radius.
 * Gerechnet wird nur in Rust (src-tauri/src/lathe.rs): Kontur als Höhenlinie über z, Werkzeugform, dilate und sweep, auch
 * die Drehzahl für das Fenster (rpmFor über lathe_parts als WebAssembly; keine endliche Zahl kommt als
 * Text). Vorgaben und Werkzeuge ab Werk: src-wasm/latheset.rs. Hier stehen nur die Typen.
 */
import { rustNow } from "../wasm/rustNow.ts";

/** für JSON: eine Zahl, die keine endliche ist, als Text (wie String()) – Rust liest sie mit Number() wie das Fenster */
const plain = (v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? String(v) : v);
/** Antwort aus Rust (lathe_parts); Zahl oder Text wie String() → Zahl */
function latheNum(op: string, args: Record<string, unknown>): number | null {
  let r: unknown = null;
  try { r = rustNow<unknown>("lathe_parts", { op, ...Object.fromEntries(Object.entries(args).map(([k, v]) => [k, plain(v)])) }); } catch { r = null; }
  return typeof r === "number" || typeof r === "string" ? Number(r) : null;
}
const warned = new Set<string>();
const noAnswer = (name: string) => { if (!warned.has(name)) { warned.add(name); console.warn(`${name}: no usable answer from Rust (WebAssembly)`); } };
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

// Raster, Werkzeugkante, dilate, sweep und simplify rechnet nur Rust (src-tauri/src/lathe.rs; Tests über tests/camParts.ts)

/** Drehzahl aus Schnittgeschwindigkeit, begrenzt – rechnet nur Rust (rpm_for in lathe.rs); ohne Antwort NaN */
export function rpmFor(vc: number, d: number, max: number): number {
  const r = latheNum("rpm", { vc, d, max });
  if (r === null) noAnswer("rpmFor");
  return r ?? NaN;
}

export interface LathePlan { runs: OpRun[]; issues: LatheIssue[]; grid: Grid; profile: Float64Array; stock: Float64Array; left: Float64Array; seconds: number; partLen: number }

// ---------------- G-Code ----------------
export interface LatheOut { xMode: "radius" | "dia" | "g8" | "g7"; xSign: 1 | -1; spindle: "auto" | "m8" | "hand"; dir: "M3" | "M4" }
