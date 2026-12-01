/**
 * AN- UND WEGFAHREN beim Fräsen von Konturen (Lead-in / Lead-out) – geplant nur in Rust (milllead.rs); hier die
 * Einstellungen und ein Abstands-Helfer
 *
 * Statt auf der Kontur einzutauchen (hinterlässt eine Marke) taucht der Fräser im Abfall ein und fährt seitlich an:
 *   Bogen:  Viertelkreis, trifft die Bahn genau tangential
 *   Linie:  Gerade unter 45° von der Abfall-Seite
 * Abfall-Seite: außen vom Teil weg, innen zur Mitte des Lochs.
 *
 * Alles hier sind Bahnen des Fräser-MITTELPUNKTS. Die Bahn selbst hält schon den Radius Abstand zum Teil – solange der
 * Mittelpunkt auf der Abfall-Seite der Bahn bleibt, kann das An-/Wegfahren das Teil nicht beschädigen.
 * Passt es nirgends, warnt Rust und fräst wie ohne Anfahren.
 *
 * Nicht zu verwechseln mit dem Parameter `lead` von millPath/millTabbed: das ist die Schrupp-Bahn, auf der der
 * Schlichtgang eintaucht.
 */
import type { P } from "./polyOffset.ts";

export type LeadType = "arc" | "line";
export interface LeadOpts { in: boolean; out: boolean; type: LeadType; len: number }
export type MillSide = "outside" | "inside";

export interface LeadMove {
  from: P;
  to: P;
  /** Punkte der Bewegung (von from bis to) – für die Prüfung und zum Rampen */
  pts: P[];
  /** nur beim Bogen: Befehl und Mittelpunkt relativ zu from */
  arc?: { cmd: "G2" | "G3"; i: number; j: number };
}
export interface LeadPlan { start: P; in: LeadMove | null; out: LeadMove | null }

export const LEAD_DEFAULT_LEN = 3;
export const LEAD_MIN = 0.1;
export const LEAD_MAX = 50;

/** Einstellungen der Form (bereinigt – können aus Projektdateien kommen); null = aus */
export function leadOptions(s: any): LeadOpts | null {
  if (!s || (s.leadIn !== true && s.leadOut !== true)) return null;
  const n = Number(s.leadLen);
  return {
    in: s.leadIn === true, out: s.leadOut === true,
    type: s.leadType === "line" ? "line" : "arc",
    len: Number.isFinite(n) && n > 0 ? Math.max(LEAD_MIN, Math.min(LEAD_MAX, n)) : LEAD_DEFAULT_LEN
  };
}

