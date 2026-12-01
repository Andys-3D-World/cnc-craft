/**
 * FLÖTEN (Nuten, die sanft ein- und auslaufen) – hier nur die Einstellungen; die Bahnen rechnet Rust (millgcode.rs,
 * flute_passes)
 *
 * Für offene Linien „auf Linie“ (Fräse): Die Tiefe läuft am Anfang über fluteIn mm von fluteStart % auf die volle
 * Frästiefe und am Ende über fluteOut mm auf fluteEnd % zurück. Felder an der Form, nur wenn eingeschaltet:
 *   flute      true
 *   fluteIn    Länge des Einlaufs (mm)      fluteOut  Länge des Auslaufs (mm)
 *   fluteStart Tiefe am Anfang (% von voll) fluteEnd  Tiefe am Ende (%)
 *   fluteEase  "linear" = gerade Schräge, sonst weich (S-Kurve ohne Knick)
 *
 * Jeder Durchgang fährt nur das Stück, das tiefer liegt als der Durchgang davor – er taucht dort ein, wo die Kurve die
 * Tiefe des vorigen Durchgangs erreicht, und kommt dort auch wieder heraus. So wird nie tiefer gefräst als die Kurve.
 */
export interface FluteOpts { in: number; out: number; start: number; end: number; linear: boolean }

export const FLUTE_DEFAULT = { in: 20, out: 20, start: 0, end: 0 };
const MAX_LEN = 5000;

const num = (v: any, d: number, lo: number, hi: number) => (typeof v === "number" && Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : d);

/** Wirkt die Einstellung an dieser Form? (offene Linie, „auf Linie“) */
export function fluteFits(s: any): boolean {
  if (!s || (s.millingMode || "outside") !== "on-line") return false;
  return s.type === "line" || s.type === "arc" || (s.type === "polyline" && !s.closed && Array.isArray(s.points) && s.points.length >= 2);
}

/** Einstellungen der Form (bereinigt – können aus Projektdateien kommen); null = aus */
export function fluteSettings(s: any): FluteOpts | null {
  if (!s || s.flute !== true) return null;
  return {
    in: num(s.fluteIn, FLUTE_DEFAULT.in, 0, MAX_LEN), out: num(s.fluteOut, FLUTE_DEFAULT.out, 0, MAX_LEN),
    start: num(s.fluteStart, FLUTE_DEFAULT.start, 0, 100), end: num(s.fluteEnd, FLUTE_DEFAULT.end, 0, 100),
    linear: s.fluteEase === "linear"
  };
}
