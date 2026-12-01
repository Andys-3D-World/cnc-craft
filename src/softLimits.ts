/**
 * MASCHINENGRENZEN VOR DEM JOBSTART (GRBL-Familie)
 *
 * Der Job ist in Werkstück-Koordinaten geschrieben. Maschine = Werkstück + WCO (Status-Bericht).
 * Die erlaubte Strecke kommt aus $130/$131/$132.
 *
 * Wo der Bereich liegt, ist NICHT immer gleich:
 *  - normales GRBL: Maschinen-Raum läuft von −Weg bis 0, auch wenn die Achse andersherum referenziert ($23)
 *  - Firmware mit „Nullpunkt an der Referenz“ (HOMING_FORCE_SET_ORIGIN, FluidNC, grblHAL-Option):
 *    bei umgekehrter Achse ($23) von 0 bis +Weg
 * Darum wird das Vorzeichen nie angenommen, sondern aus der aktuellen Position abgeleitet. Lässt sie keinen
 * eindeutigen Schluss zu, gibt es eine Warnung statt eines falschen Ergebnisses.
 * Was immer stimmt: Ein Job, der breiter ist als der Weg, passt nie – egal wo der Nullpunkt liegt.
 *
 * Was nicht zu berechnen ist (G92, G10, anderes G5x, G28/G30, Antasten, G91 aus unbekannter Lage),
 * wird als Hinweis gemeldet; die Fahrten danach zählen nicht, statt falsch zu zählen.
 * Gerechnet wird nur in Rust (src-tauri/src/softlimits.rs, ui/limitGuard.ts ruft es); hier die Typen und axisRange.
 */

export type LimitNote = "offsets" | "wcs" | "homeMove" | "probe" | "tlo" | "relative" | "cycle";

export interface JobExtents {
  /** Werkstück-Koordinaten [X, Y, Z]; used = Achse kommt im Job vor */
  min: number[]; max: number[]; used: boolean[];
  /** Z nach einem Werkzeugwechsel (M0/M1/M6): dort kann Z neu genullt werden → nur Warnung */
  zLater: { min: number; max: number } | null;
  /** G53-Ziele: schon Maschinen-Koordinaten */
  machMin: number[]; machMax: number[]; machUsed: boolean[];
  notes: LimitNote[];
}

export interface ScanStart {
  wpos?: number[];        // aktuelle Werkstück-Position (für relative Fahrten am Anfang)
  wco?: number[];         // Versatz (für relative Fahrten nach G53)
  activeWcs?: string;     // "G54" … ("" = unbekannt)
}

export interface LimitEnv {
  /** $130/$131/$132 in mm; NaN oder ≤ 0 = unbekannt */
  travel: number[];
  /** $23 (Bit 0 = X, 1 = Y, 2 = Z) */
  homeDirMask: number;
  /** $27 in mm (Rückzug nach dem Referenzieren) */
  pulloff: number;
  /** Maschine referenziert? Sonst ist die Maschinen-Position nur ein Zählerstand */
  homed: boolean;
  mpos: number[];
  wpos: number[];
  /** Achsen, die nicht geprüft werden (z. B. Drehachse auf dem Y-Motor) */
  skip?: number[];
}

export interface LimitOver {
  axis: "X" | "Y" | "Z";
  /** "+"/"−" = so weit darüber in dieser Richtung, "span" = Job breiter als der Weg */
  kind: "+" | "-" | "span";
  by: number;
}

export interface LimitResult {
  over: LimitOver[];           // sicher zu weit → Start sperren
  zLaterOver: LimitOver[];     // Z nach dem Werkzeugwechsel: nur Warnung
  unknownAxes: ("X" | "Y" | "Z")[]; // Lage nicht prüfbar (ohne die Breite)
  noSettings: ("X" | "Y" | "Z")[];  // $13x fehlt
  notHomed: boolean;
}

/**
 * Erlaubter Maschinen-Bereich einer Achse aus Weg und aktueller Position, oder null, wenn nicht eindeutig.
 * Normal: [−Weg, 0]. Nur mit umgekehrter Achse und positiver Position: [0, +Weg] (Nullpunkt an der Referenz).
 */
export function axisRange(travel: number, mpos: number, inverted: boolean, pulloff = 1): [number, number] | null {
  if (!(travel > 0) || !isFinite(mpos)) return null;
  const tol = Math.max(1, pulloff || 0) + 0.5;
  if (mpos < -travel - tol || mpos > travel + tol) return null;
  if (mpos < -tol) return [-travel, 0];
  if (mpos > tol) return inverted ? [0, travel] : null;
  return inverted ? null : [-travel, 0]; // nahe 0 mit umgekehrter Achse: beide Lagen möglich
}

