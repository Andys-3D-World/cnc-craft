/**
 * KOSTEN RECHNEN (ohne Oberfläche): Maschine, Material, Arbeit, Kleinteile, Aufschlag mit Mengenrabatt.
 * Aus ui/costCalc.ts hierher verschoben, damit Test und Rust-Zwilling (src-tauri/src/calcops.rs) es ohne Fenster rechnen.
 */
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

/** Aufschlag für die Stückzahl: größte Staffel, deren „ab“ erreicht ist (0 Stück = Staffel aus) */
export function markupFor(o: Pick<CostOptions, "qty" | "markup" | "tiersOn" | "tiers">): { markup: number; tier: boolean } {
  if (!o.tiersOn) return { markup: o.markup, tier: false };
  let best: { qty: number; markup: number } | null = null;
  for (const x of o.tiers) if (x.qty > 1 && o.qty >= x.qty && (!best || x.qty > best.qty)) best = x;
  return best ? { markup: best.markup, tier: true } : { markup: o.markup, tier: false };
}

/** Kosten aus Laufzeit (s) und Fläche (m² ohne Verschnitt) für ein Stück */
export function calcCost(timeS: number, rawAreaM2: number, o: CostOptions): CostResult {
  const qty = Math.max(1, Math.round(o.qty));
  const areaM2 = rawAreaM2 * (1 + o.waste / 100);
  const machine = timeS / 3600 * o.machineRate * qty;
  const material = areaM2 * o.matPrice * qty;
  const labor = (o.setupMin + o.pieceMin * qty) / 60 * o.laborRate;
  const extras = o.extra * qty;
  const total = machine + material + labor + extras;
  const perPiece = total / qty;
  const m = markupFor(o);
  const pricePiece = perPiece * (1 + m.markup / 100);
  return { timeS, areaM2, machine, material, labor, extras, total, perPiece, pricePiece, priceTotal: pricePiece * qty, markup: m.markup, tier: m.tier };
}
