/**
 * FLEX-SCHARNIER (Living Hinge): Schnittmuster, mit dem sich eine Platte (Sperrholz, MDF, Acryl dünn) biegen lässt
 * (Fenster: editor/hingeGen.ts)
 *
 * Viele parallele Schnitte quer zur Biegung, Spalte für Spalte um eine halbe Teilung versetzt. Zwischen den Schnitten
 * einer Spalte bleibt ein Steg stehen – so hängt alles zusammen, und die dünnen Streifen verdrehen sich beim Biegen.
 * Muster:
 *   lines  gerade Schnitte (klassisch)
 *   wave   Wellenlinien (biegt sich weicher, sieht schöner aus)
 *   slots  Langlöcher mit einstellbarer Breite (für dickes Material oder wenn der Laser-Schnitt zu schmal ist)
 * Die Schnitte laufen senkrecht (Biegeachse senkrecht), die Scharnier-Zone liegt waagerecht mittig in der Platte.
 * Oben und unten bleibt immer ein Rand (= Steg), damit die Platte außen ganz bleibt.
 *
 * Gerechnet wird nur in Rust (src-tauri/src/generators.rs) – hier rufen die Fenster es sofort in der WebAssembly-Datei auf.
 * Alles in mm, Y nach oben, Platte links unten bei (0, 0).
 */
import { rustNow } from "./wasm/rustNow.ts";
export type XY = [number, number];
export type HingePattern = "lines" | "wave" | "slots";
export const HINGE_PATTERNS: HingePattern[] = ["lines", "wave", "slots"];

export interface HingeOptions {
  pattern: HingePattern;
  width: number;      // Platte Breite (mm)
  height: number;     // Platte Höhe = Länge der Biegeachse (mm)
  panel: boolean;     // Umriss der Platte mit ausgeben (sonst nur das Muster)
  length: number;     // Breite der Scharnier-Zone (mm)
  spacing: number;    // Abstand der Schnitte (mm)
  cut: number;        // Länge eines Schnitts (mm)
  bridge: number;     // Steg zwischen zwei Schnitten (mm)
  amplitude: number;  // Welle: Ausschlag (mm)
  slotWidth: number;  // Langloch: Breite (mm)
  thickness: number;  // Materialdicke (mm) – nur für Hinweise und den Vorschlag
}

export interface HingeLine { pts: XY[]; closed: boolean }

export interface HingeResult {
  outline: XY[] | null;   // Platte (geschlossen), null ohne Platte
  lines: HingeLine[];     // Schnitte (offen) bzw. Langlöcher (geschlossen)
  columns: number;        // Spalten
  x0: number; x1: number; // Scharnier-Zone
  cutLength: number;      // gesamte Schnittlänge (mm)
  radius90: number;       // so eng lässt sich die Zone um 90° biegen (Innenradius, mm)
  radius180: number;
  warnings: string[];     // Übersetzungs-Schlüssel
}

/** sofort in Rust (WebAssembly); ohne Antwort ein Fehler – eine eigene Rechnung hat das Fenster nicht mehr */
function inRust<T>(cmd: string, args: unknown): T {
  const r = rustNow<T>(cmd, args);
  if (r === null || (typeof r === "object" && !Array.isArray(r) && "err" in (r as object))) throw new Error(`${cmd}: Rust (WebAssembly) is not available`);
  return r;
}

/** Werte passend zur Materialdicke (Faustregeln, generators.rs) */
export const suggestForThickness = (t: number): Pick<HingeOptions, "spacing" | "cut" | "bridge" | "amplitude" | "slotWidth"> =>
  inRust("gen_parts", { op: "suggest", t });

/** Das Scharnier: Platte (auf Wunsch) und Schnitte (generators.rs) */
export const livingHinge = (o: HingeOptions): HingeResult => inRust("gen_check", { job: { kind: "hinge", hinge: o } });
