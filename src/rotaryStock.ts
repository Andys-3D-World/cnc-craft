/**
 * DREHACHSE – Form des Rohteils. Gerechnet wird nur in Rust (src-tauri/src/rotarystock.rs, als WebAssembly);
 * Tests in tests/rotaryStock.test.ts und tests/rotaryStockRust.test.ts
 *
 * rund · rechteckig/quadratisch · regelmäßiges Vieleck (Schlüsselweite = Abstand zweier Flächen) · Kegel.
 * Abwicklung: Das blaue Band zeigt die Flächen nebeneinander (u = Weg rundherum, 0 … Umfang). Fläche 1 liegt bei
 * A = 0 oben, die nächste folgt in Richtung +u. Kegel: Band läuft mit dem Durchmesser schmaler/breiter,
 * seine Mitte ist die Linie, die bei A = 0 oben liegt.
 */
import { rustNow } from "./wasm/rustNow.ts";

export type StockShape = "round" | "rect" | "poly" | "cone";

export interface RotaryStock {
  shape: StockShape;
  diameter: number;           // rund: Ø
  width: number; height: number;  // rechteckig: Fläche 1 ist width breit, height hoch (Abstand oben–unten)
  sides: number; flats: number;   // Vieleck: Anzahl Seiten, Schlüsselweite
  d0: number; d1: number; coneLen: number; // Kegel: Ø am Anfang (entlang = 0), am Ende, Länge
}

export interface Face {
  k: number;        // 0, 1, …
  width: number;
  apothem: number;  // Abstand Achse – Fläche
  angle: number;    // A (Grad), bei dem diese Fläche oben liegt
  start: number; end: number; center: number; // Lage im Band (u)
}

export const isPrism = (s: RotaryStock) => s.shape === "rect" || s.shape === "poly";

/** Zahlen, die keine endlichen sind, kommen als Text */
const dec = (v: unknown): any => v === "NaN" ? NaN : v === "Infinity" ? Infinity : v === "-Infinity" ? -Infinity
  : Array.isArray(v) ? v.map(dec) : v && typeof v === "object" ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, dec(x)])) : v;
/** gerechnet wird nur in Rust (rotarystock.rs, als WebAssembly); ohne Antwort ein Fehler */
function stockNow<T>(what: string, s: RotaryStock, extra: Record<string, number> = {}): T {
  const r = rustNow<unknown>("rotary_parts", { op: "stock", what, stock: JSON.parse(JSON.stringify(s)), ...extra });
  if (r === null) throw new Error(`rotary stock ${what}: no answer from Rust (WebAssembly)`);
  return dec(r) as T;
}

/** Flächen in Reihenfolge rundherum (rund und Kegel: keine) */
export const faces = (s: RotaryStock): Face[] => stockNow<Face[]>("faces", s);
/** Weg einmal rundherum (Kegel: am dicksten Ende – so breit ist das Band höchstens) */
export const perimeter = (s: RotaryStock): number => stockNow<number>("perimeter", s);
/** Radius der Stelle, die beim Drehen am weitesten herausragt */
export const cornerRadius = (s: RotaryStock): number => stockNow<number>("cornerRadius", s);
/** Abstand Achse – Z 0: Fläche 1 bzw. Kegel am Anfang bzw. Oberkante des runden Teils */
export const refRadius = (s: RotaryStock): number => stockNow<number>("refRadius", s);
/** Bis hierhin (von der Fläche aus gemessen) ist Material bis zur Achse */
export const minRadius = (s: RotaryStock): number => stockNow<number>("minRadius", s);
/** Kegel: Radius an der Stelle entlang der Achse (außerhalb der Länge bleibt es beim Endmaß) */
export const coneRadius = (s: RotaryStock, along: number): number => stockNow<number>("coneRadius", s, { along });
/** Kegel: Mitte des Bands (u), liegt bei A = 0 oben */
export const coneCenter = (s: RotaryStock): number => stockNow<number>("coneCenter", s);
/** Querschnitt bei A = 0 (y, z um die Achse): Ecken beim Vieleck, sonst Kreis mit n Punkten */
export const sectionAt = (s: RotaryStock, along: number, n = 72): [number, number][] => stockNow<[number, number][]>("sectionAt", s, { along, n });
/** Abstand Achse – Oberfläche in Richtung phi (von +Z nach +Y) – für die Tiefe in der Simulation */
export const surfaceRadius = (s: RotaryStock, along: number, phi: number): number => stockNow<number>("surfaceRadius", s, { along, phi });
