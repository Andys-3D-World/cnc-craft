/**
 * LINEAL, WINKELMESSER, UHR-ZIFFERBLATT – Skalen zum Lasern oder Fräsen (Fenster: editor/scaleGen.ts)
 *
 * Lineal: mm (Striche je 1 mm, halb lang je 5 mm, lang je 10 mm, Zahlen in cm) oder Zoll (je 1/16", Zahlen je Zoll).
 *   Gemessen wird an der Oberkante, die Skala beginnt einen Rand vom linken Ende entfernt. Auf Wunsch ein Loch zum
 *   Aufhängen am rechten Ende.
 * Winkelmesser: Halbkreis mit Steg unten, Striche je 1°, 5°, 10°, Zahlen je 10°, Kreuz im Mittelpunkt (0°-Linie).
 * Zifferblatt: Kreis, 60 Minuten-Striche, 12 Stunden-Striche, Zahlen 1 … 12 (arabisch oder römisch) oder keine,
 *   Loch für das Uhrwerk in der Mitte.
 *
 * Ausgabe: Umriss (schneiden), Löcher (schneiden), Striche (gravieren als Linie), Beschriftung als Position + Text
 * (das Fenster setzt sie in Einzellinien-Schrift). Alles in mm, Y nach oben.
 */
export type XY = [number, number];
export type ScaleKind = "ruler" | "protractor" | "clock";
export const SCALE_KINDS: ScaleKind[] = ["ruler", "protractor", "clock"];
export type Numerals = "arabic" | "roman" | "none";
export const NUMERALS: Numerals[] = ["arabic", "roman", "none"];

export interface ScaleOptions {
  kind: ScaleKind;
  unit: "mm" | "inch";    // Lineal
  length: number;         // Lineal: Messlänge (mm bzw. Zoll)
  width: number;          // Lineal: Breite (mm)
  holeD: number;          // Lineal: Aufhänge-Loch Ø (0 = keins)
  radius: number;         // Winkelmesser: Radius (mm)
  diameter: number;       // Zifferblatt: Ø (mm)
  numerals: Numerals;     // Zifferblatt
  centerHole: number;     // Zifferblatt: Loch für das Uhrwerk (mm, 0 = keins)
  textH: number;          // Schrifthöhe (mm)
}

export interface Label { text: string; x: number; y: number; h: number; angle: number } // Mitte des Textes, Drehung (rad)
export interface ScaleResult {
  outline: XY[];          // geschlossen
  holes: XY[][];          // geschlossen
  ticks: XY[][];          // offene Linien
  labels: Label[];
  w: number; h: number;
  warnings: string[];
}

/** Strichlänge auf dem Lineal: Stufe 0 = kürzester Strich … */
export function rulerTicks(unit: "mm" | "inch", length: number): { pos: number; level: number; label: string | null }[] {
  const out: { pos: number; level: number; label: string | null }[] = [];
  if (unit === "mm") {
    const n = Math.floor(length + 1e-9);
    for (let i = 0; i <= n; i++) out.push({ pos: i, level: i % 10 === 0 ? 2 : i % 5 === 0 ? 1 : 0, label: i % 10 === 0 ? String(i / 10) : null });
  } else {
    const n = Math.floor(length * 16 + 1e-9);
    for (let i = 0; i <= n; i++) {
      const level = i % 16 === 0 ? 4 : i % 8 === 0 ? 3 : i % 4 === 0 ? 2 : i % 2 === 0 ? 1 : 0;
      out.push({ pos: i * 25.4 / 16, level, label: i % 16 === 0 ? String(i / 16) : null });
    }
  }
  return out;
}
