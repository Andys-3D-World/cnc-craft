/**
 * TROCHOIDAL ENTLANG DER KONTUR – hier nur die Einstellungen; die Kreise plant Rust (millgcode.rs, trochoid_plan)
 *
 * Statt die volle Nut auf einmal zu fräsen, fährt der Fräser kleine Kreise, deren Mitte auf der Kontur wandert: Er greift
 * immer nur ein wenig ein. Dafür wird die Nut breiter (troW in % vom Fräser-Ø) – immer zur Abfall-Seite. Danach fährt
 * die normale Kontur auf Maß. Felder an der Form, nur wenn eingeschaltet:
 *   tro true, troW Nutbreite in % vom Ø, troStep Vorschub je Kreis in % vom Ø, troDown Zustellung in mm (0 = vom Fräser)
 *
 * Sicher, weil die Mitte der Kreise um Fräser-Radius + Kreisradius neben der Kontur liegt: Der Fräser berührt das Teil nie.
 * Die Nut ist höchstens doppelt so breit wie der Fräser – dann bleibt in der Mitte der Kreise nichts stehen.
 */
export const TRO_DEFAULT = { w: 160, step: 10 };
export const TRO_W_MIN = 120, TRO_W_MAX = 200, TRO_STEP_MIN = 2, TRO_STEP_MAX = 40;

export interface TroOpts { w: number; step: number; down: number }

const num = (v: any, d: number, lo: number, hi: number) => (typeof v === "number" && Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : d);

/** Wirkt die Einstellung an dieser Form? (geschlossene Kontur außen oder innen) */
export function troFits(s: any): boolean {
  const m = s?.millingMode || "outside";
  return !!s && (m === "outside" || m === "inside") && (s.type === "circle" || (s.type === "polyline" && s.closed === true));
}

/** Einstellungen der Form (bereinigt); null = aus */
export function troSettings(s: any): TroOpts | null {
  if (!s || s.tro !== true) return null;
  return { w: num(s.troW, TRO_DEFAULT.w, TRO_W_MIN, TRO_W_MAX), step: num(s.troStep, TRO_DEFAULT.step, TRO_STEP_MIN, TRO_STEP_MAX), down: num(s.troDown, 0, 0, 200) };
}
