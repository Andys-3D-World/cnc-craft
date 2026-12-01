/**
 * GEWINDE FRÄSEN (Innen- und Außengewinde mit dem Gewindefräser) – Bahn wie in Fusion 360. Gerechnet nur in Rust
 * (millgcode.rs, thread_path); hier steht nur noch, was das Gewinde für die 3D-Ansicht beschreibt.
 *
 * Der Fräser fährt eine Schraubenlinie (G2/G3 mit Z): pro Umdrehung genau eine Steigung.
 * Metrisches ISO-Gewinde (60°): Innengewinde – Zahnspitzen bis zum Nenn-Ø D;
 * Außengewinde – Zahnspitzen bis zum Kern-Ø d3 = D − 1,22687 · P.
 * Immer Gleichlauf (Spindel rechts, M3):
 *   innen G3 – Rechtsgewinde von unten nach oben, Linksgewinde von oben nach unten
 *   außen G2 – Rechtsgewinde von oben nach unten, Linksgewinde von unten nach oben
 * Ein- und Ausfahren im Bogen, tangential und schon mit Steigung (der Zahn bleibt im Gewindegang):
 *   innen ein Halbkreis von der Lochmitte aus, außen ein Viertelkreis von außen.
 * Mehrere Durchgänge: radial gleichmäßig vom ersten Kontakt mit dem Material bis zur vollen Tiefe,
 * auf Wunsch ein Leerdurchgang (gleiche Bahn noch einmal – glättet die Flanken).
 * Der Vorschub gilt an der Schneide – der Mittelpunkt des Fräsers fährt innen langsamer, außen schneller.
 * Einzahn-Fräser schneiden jede Steigung: dann kommt die Steigung aus der ISO-Tabelle (M8 → 1,25).
 */

export interface ThreadInfo {
  cx: number; cy: number; D: number; P: number; internal: boolean; left: boolean; length: number;
  majorD: number; minorD: number; // Gewinde im Material: außen Spitzen, innen Grund (für die 3D-Ansicht)
}
