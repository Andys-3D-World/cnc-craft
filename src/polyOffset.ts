/**
 * KONTUR-VERSATZ (Werkzeugradius-Korrektur) für geschlossene Konturen – gerechnet nur in Rust (polyoffset.rs, hier sofort
 * als WebAssembly). Fläche und „Punkt innen?“ bleiben hier: Einzeiler, die beim Zeichnen tausendfach gefragt werden.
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

export function polygonArea(pts: P[]): number {
  let a = 0;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) a += pts[j].x * pts[i].y - pts[i].x * pts[j].y;
  return a / 2;
}

export function pointInPoly(px: number, py: number, poly: P[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const xi = poly[i].x, yi = poly[i].y, xj = poly[j].x, yj = poly[j].y;
    if (((yi > py) !== (yj > py)) && (px < ((xj - xi) * (py - yi)) / (yj - yi) + xi)) inside = !inside;
  }
  return inside;
}

function inRust<T>(args: Record<string, unknown>): T {
  const r = rustNow<T>("polyoffset_parts", args);
  if (r === null) throw new Error(`polyoffset ${String(args.op)}: no answer from Rust (WebAssembly)`);
  return r;
}
const plain = (pts: P[]) => pts.map(p => ({ x: p.x, y: p.y }));

/**
 * @param polygon  geschlossene Kontur in mm (letzter Punkt != erster Punkt)
 * @param d        > 0 nach außen, < 0 nach innen, 0 = unverändert
 * @param arcTol   maximale Abweichung der Bögen in mm
 * @returns Konturen, gegen den Uhrzeigersinn orientiert
 */
export function offsetPolygon(polygon: P[], d: number, arcTol = 0.01): P[][] {
  return inRust({ op: "offset", pts: plain(polygon), d, tol: arcTol });
}

/**
 * Geschlossene Kontur vereinfachen (Douglas-Peucker): Punkte, die weniger als tol von der Verbindungslinie
 * ihrer Nachbarn abweichen, fallen weg. Für die Anzeige der Fräserbreite – spart bei sehr vielen Punkten viel Zeit.
 */
export function simplifyPolygon(pts: P[], tol: number): P[] {
  if (pts.length < 8) return pts;
  return inRust<number[]>({ op: "simplify", pts: plain(pts), tol, closed: true }).map(i => pts[i]);
}

/** Offene Linie vereinfachen (Douglas-Peucker): Anfang und Ende bleiben, Abweichung höchstens tol */
export function simplifyPolyline(pts: P[], tol: number): P[] {
  if (pts.length < 3) return pts;
  return inRust<number[]>({ op: "simplify", pts: plain(pts), tol, closed: false }).map(i => pts[i]);
}
