/**
 * LAUFZEIT MIT BESCHLEUNIGUNG (wie der GRBL-Planer rechnet)
 *
 * Eine Schätzung, die näher dran ist – nicht „exakt“: Übertragung, Überschreibungen und Firmware-Eigenheiten fehlen.
 *  - je Bewegung: Vorschub, begrenzt durch $110–$112; Beschleunigung, begrenzt durch $120–$122
 *  - je Ecke: Kurvengeschwindigkeit aus der Kurvenabweichung $11 (viele kurze Stücke und Bögen hängen daran)
 *  - Vorausschau: die Maschine muss am Ende ihres Puffers anhalten können (16 Blöcke bei GRBL)
 * Ein Durchlauf rückwärts, einer vorwärts: O(n), auch bei Millionen Zeilen schnell. Keine Abhängigkeiten (Tests: `npm test`).
 */

export interface MotionLimits {
  accel: number[];      // $120–$122, mm/s²
  maxRate: number[];    // $110–$112, mm/min
  junctionDev: number;  // $11, mm
  arcTol?: number;      // $12, mm (Standard 0,002): so fein teilt die Steuerung Bögen
  lookahead: number;    // Blöcke im Puffer
  source?: "machine" | "saved" | "default";
}

export interface PlanInput {
  n: number;
  x0: ArrayLike<number>; y0: ArrayLike<number>; z0: ArrayLike<number>;
  x1: ArrayLike<number>; y1: ArrayLike<number>; z1: ArrayLike<number>;
  /** gewünschter Vorschub in mm/min; 0 = Eilgang (so schnell, wie die Achsen dürfen) */
  rate: ArrayLike<number>;
  /** Weglänge (mit Drehachse länger als die XYZ-Strecke) */
  len: ArrayLike<number>;
  /** 1 = davor steht die Maschine (G4, M3, M5 …) */
  stop: ArrayLike<number>;
  dwell: ArrayLike<number>;
  /** Bogen: Radius (0 = gerade); arcIn = 1: Stück innerhalb des Bogens (nicht das erste) */
  arcR?: ArrayLike<number>;
  arcIn?: ArrayLike<number>;
}
