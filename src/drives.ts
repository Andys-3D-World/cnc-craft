/**
 * ANTRIEBE im Zahnrad-Generator: Zahnstange, Zahnriemenscheibe und Kettenrad (Fenster: editor/gearGen.ts)
 *
 * Zahnstange: Bezugsprofil wie beim Stirnrad (Modul m, Eingriffswinkel α, Kopf m, Fuß 1,25·m), gerade Flanken.
 *   Teilung p = π·m, Zahndicke auf der Teillinie p/2 − Spiel/2. Auf Wunsch ein Ritzel (Stirnrad) dazu – dessen
 *   Mitte liegt m·z/2 über der Teillinie.
 * Zahnriemenscheibe: Außen-Ø = z·P/π − 2u (P = Teilung, u = Abstand Teillinie–Riemen-Unterseite). Die Rillen sind
 *   eine Näherung des Riemenprofils (Flanken + gerundeter Grund) – für Lasern/Fräsen genau genug, vorher eine
 *   Probe mit dem eigenen Riemen machen. Auf Wunsch zwei Bordscheiben (Ø + 4 mm) zum Aufkleben.
 * Kettenrad (Rollenkette nach ISO 606): Teilkreis D = p / sin(180°/z), Rollenbett-Radius ri = 0,505·d1 + 0,069·∛d1,
 *   Kopfkreis ≈ p·(0,6 + cot(180°/z)). Zahnflanken: Kreis um die Nachbarrolle mit Radius p − ri – so dreht sich die
 *   Rolle beim Ein- und Auslaufen frei heraus.
 *
 * Gerechnet wird nur in Rust (src-tauri/src/geargen.rs); hier bleiben die Tabellen der Riemen und Ketten fürs Fenster.
 * Alles in mm, Y nach oben. Räder: Mitte (0, 0), Nut nach +Y.
 * Zahnstange: Teillinie bei y = 0, erster Zahn bei x = 0.
 */

// ---------- Zahnstange ----------

export interface RackOptions { module: number; pressureAngle: number; backlash: number; teeth: number; back: number }

export type BeltProfile = "gt2" | "htd3m" | "htd5m" | "t5";
export const BELT_PROFILES: BeltProfile[] = ["gt2", "htd3m", "htd5m", "t5"];
/** Teilung P, 2u (Außen-Ø = Teilkreis − 2u), Rillentiefe h, halbe Breite oben/unten, Rundung im Grund */
export const BELTS: Record<BeltProfile, { pitch: number; pld2: number; depth: number; wTop: number; wBot: number; r: number }> = {
  gt2: { pitch: 2, pld2: 0.508, depth: 0.76, wTop: 0.68, wBot: 0.555, r: 0.555 },
  htd3m: { pitch: 3, pld2: 0.762, depth: 1.2, wTop: 1.0, wBot: 0.86, r: 0.86 },
  htd5m: { pitch: 5, pld2: 1.143, depth: 2.1, wTop: 1.7, wBot: 1.5, r: 1.5 },
  t5: { pitch: 5, pld2: 0.85, depth: 1.25, wTop: 1.45, wBot: 1.0, r: 0.3 },
};

export interface ChainSize { id: string; p: number; d1: number }
/** gängige Rollenketten (ISO 606 / DIN 8187/8188) – Teilung p und Rollen-Ø d1 */
export const CHAINS: ChainSize[] = [
  { id: "04C", p: 6.35, d1: 3.3 },
  { id: "05B", p: 8, d1: 5 },
  { id: "06C", p: 9.525, d1: 5.08 },
  { id: "06B", p: 9.525, d1: 6.35 },
  { id: "08A", p: 12.7, d1: 7.92 },
  { id: "08B", p: 12.7, d1: 8.51 },
  { id: "bike", p: 12.7, d1: 7.75 },
  { id: "10A", p: 15.875, d1: 10.16 },
  { id: "10B", p: 15.875, d1: 10.16 },
  { id: "12B", p: 19.05, d1: 12.07 },
];
