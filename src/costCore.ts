/**
 * KOSTEN RECHNEN (ohne Oberfläche): Maschine, Material, Arbeit, Kleinteile, Aufschlag mit Mengenrabatt.
 * Aus ui/costCalc.ts hierher verschoben, damit Test und Rust-Zwilling (src-tauri/src/calcops.rs) es ohne Fenster rechnen.
 */
import { calcNow } from "./calcOpsRust.ts";

export interface CostOptions {
  machineRate: number;  // €/h Maschine (Strom, Verschleiß, Fräser/Röhre)
  matPrice: number;     // €/m² Material
  matArea: "parts" | "sheet";
  waste: number;        // % Verschnitt auf die Materialfläche
  setupMin: number;     // Minuten Einrichten pro Auftrag
  pieceMin: number;     // Minuten Nacharbeit pro Stück (schleifen, verpacken)
  laborRate: number;    // €/h eigene Arbeit
  extra: number;        // € pro Stück (Kleinteile, Verpackung)
  qty: number;          // Stückzahl
  markup: number;       // % Aufschlag
  currency: string;
  prices: { name: string; price: number }[];  // Material-Preisliste (€/m²)
  matName: string;      // gewählter Eintrag der Preisliste ("" = Preis von Hand)
  tiersOn: boolean;     // Mengenrabatt an
  tiers: { qty: number; markup: number }[];   // ab qty Stück gilt dieser Aufschlag
}

export interface CostResult {
  timeS: number;          // Maschinenzeit für ein Stück (s)
  areaM2: number;         // Materialfläche für ein Stück (m², mit Verschnitt)
  machine: number; material: number; labor: number; extras: number;  // gesamt für alle Stück
  total: number; perPiece: number; pricePiece: number; priceTotal: number;
  markup: number; tier: boolean;   // benutzter Aufschlag, aus einer Mengenrabatt-Staffel?
}

/** Kosten eines Auftrags (Maschine, Material mit Verschnitt, Arbeit, Aufschlag nach Stückzahl). Rechnet nur Rust (calcops.rs) */
export const calcCost = (timeS: number, areaM2: number, o: CostOptions): CostResult => calcNow({ op: "cost", timeS, areaM2, o });
