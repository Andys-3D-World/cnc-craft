/**
 * KONTUR-VERSATZ (Werkzeugradius-Korrektur) für geschlossene Konturen – gerechnet nur in Rust (polyoffset.rs, hier sofort
 * als WebAssembly). „Punkt innen?“ bleibt hier: beim Zeichnen tausendfach gefragt.
 *
 * Außen fräsen  = Kontur um den Werkzeugradius nach außen schieben
 * Innen fräsen  = Kontur um den Werkzeugradius nach innen schieben
 *
 * Verfahren (in Rust):
 *   1. Jede Kante um "d" verschieben. An Ecken, wo eine Lücke entsteht,
 *      wird ein Bogen eingefügt (runde Ecken, wie es der Fräser auch macht).
 *   2. Dabei entstehen an engen Stellen Schlaufen, die sich überkreuzen.
 *      Alle Kreuzungspunkte werden gesucht und die Linie dort aufgeteilt.
 *   3. Nur die Stücke, die überall mindestens |d| von der Originalkontur
 *      entfernt sind, bleiben übrig. Das ist genau die Bahn des Fräsers.
 *
 * Ergebnis: eine oder mehrere Konturen (z.B. zerfällt eine Engstelle in zwei),
 * oder gar keine, wenn das Werkzeug zu dick für die Form ist.
 */
import { rustNow } from "./wasm/rustNow.ts";

export interface P { x: number; y: number; }

const plain = (pts: P[]) => pts.map(p => ({ x: p.x, y: p.y }));
let offsetWarned = false;

/**
 * @param polygon  geschlossene Kontur in mm (letzter Punkt != erster Punkt)
 * @param d        > 0 nach außen, < 0 nach innen, 0 = unverändert
 * @param arcTol   maximale Abweichung der Bögen in mm
 * @returns Konturen, gegen den Uhrzeigersinn orientiert; ohne Antwort aus Rust keine (dann entsteht nichts)
 */
export function offsetPolygon(polygon: P[], d: number, arcTol = 0.01): P[][] {
  const r = rustNow<P[][]>("polyoffset_parts", { op: "offset", pts: plain(polygon), d, tol: arcTol });
  if (Array.isArray(r)) return r;
  if (!offsetWarned) { offsetWarned = true; console.warn("offsetPolygon: no answer from Rust (WebAssembly)"); }
  return [];
}
