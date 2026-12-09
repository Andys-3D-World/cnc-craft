/**
 * KAMERA AM MASCHINENKOPF: Offset und Fadenkreuz – hier nur noch Typen und Grenzwerte. Gerechnet wird nur in Rust
 * (src-tauri/src/cameraoffset.rs, gerufen über cameraOffsetRust.ts).
 *
 * Festlegung des Vorzeichens (überall gleich):
 *     Offset = Fadenkreuz-Punkt − Werkzeug-Mitte
 * Beispiel: Die Kamera sitzt 40 mm rechts (+X) und 10 mm vor (−Y) dem Fräser → Offset X = +40, Y = −10.
 *
 * Daraus folgt alles Weitere:
 *   - Zeigt das Fadenkreuz auf Punkt P, steht das Werkzeug bei P − Offset. Soll P der neue Nullpunkt sein, hat die
 *     aktuelle Position also die Werkstück-Koordinate −Offset: G10 L20 P0 X(−Offset X) Y(−Offset Y). Keine Bewegung.
 *   - Soll das Werkzeug auf P fahren, fährt es um +Offset; danach G10 L20 P0 X0 Y0.
 *   - Messen: Werkzeug macht bei M1 eine Marke; das Fadenkreuz steht auf der Marke, wenn der Kopf bei M2 ist.
 *     Dann gilt M2 + Offset = M1, also Offset = M1 − M2.
 *
 * Immer G10 L20 P0 (aktives System), nie G92 und nie Z.
 */
export interface Offset { x: number; y: number }

/** Größter sinnvoller Betrag: Eingabefehler (Komma vergessen …) werden so nicht zu einem Nullpunkt weit weg */
export const OFFSET_MAX = 2000;
/** Darunter gilt ein gemessener Offset als „nicht gemessen“ (Kopf wurde zwischen den Schritten kaum bewegt) */
export const MEASURE_MIN = 0.05;
/** So nah muss der Kopf nach der Fahrt am Ziel stehen, sonst wird kein Nullpunkt gesetzt */
export const ARRIVE_TOLERANCE = 0.02;

export type OffsetProblem = "" | "unset" | "zero";

export interface DrivePlan {
  /** Fahrweg in X/Y (= Offset) */
  dx: number;
  dy: number;
  /** Länge des Fahrwegs */
  dist: number;
  /** Wie weit Z vorher hochfährt (0 = steht schon hoch genug) */
  lift: number;
  /** Maschinen-Z nach dem Anheben */
  liftTo: number;
  /** Maschinen-Ziel in X/Y – nach der Fahrt wird damit geprüft, ob der Kopf wirklich dort steht */
  target: [number, number];
  /** Befehle der Reihe nach (als Jog: GRBL lehnt sie bei Soft-Limits ab, statt in einen Alarm zu laufen) */
  liftCmd: string;
  moveCmd: string;
  zeroCmd: string;
  /** X/Y-Achsen, bei denen das Ziel außerhalb des Betts läge */
  outside: number[];
}
