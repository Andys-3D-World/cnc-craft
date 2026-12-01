/**
 * ÄHNLICHES AUSWÄHLEN: offene Formen, gleiche Ebene, gleiche Größe (Rechnung, Tests in tests/selectSimilar.test.ts).
 * Teile = Gruppe oder einzelne Form. Größe wird am Teil gemessen, damit ein Text oder eine Gruppe als Ganzes vergleicht.
 */
/** Toleranz beim Größenvergleich in mm */
export const SIZE_TOL_MM = 0.1;

export function isOpenShape(s: any): boolean {
  if (s.type === "line" || s.type === "arc") return true;
  return s.type === "polyline" && !s.closed;
}



/** Alle Formen, deren Schlüssel einer der Bezugs-Formen gleicht */
export function shapesWithSameKey<T>(all: T[], refs: T[], keyOf: (s: T) => string): T[] {
  const keys = new Set(refs.map(keyOf));
  return all.filter(s => keys.has(keyOf(s)));
}
