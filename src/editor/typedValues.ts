/**
 * GETIPPTE MASSE BEIM ZEICHNEN – nur die Rechnung, ohne Oberfläche (mit `npm test` prüfbar)
 *
 * Während eine Linie, ein Rechteck, eine Ellipse … gezeichnet wird, kann man Zahlen tippen (typedBox.ts zeigt die
 * Felder an der Maus). Ein getipptes Feld ist „gesperrt“: es gilt statt der Maus. Leere Felder folgen weiter der Maus.
 *
 *   Linie                  Länge, Winkel     Winkel in Grad, 0° = nach rechts, gegen den Uhrzeigersinn
 *   Rechteck/Ellipse/Langloch  Breite, Höhe   die Richtung (links/rechts, oben/unten) bestimmt die Maus
 *   Polygon/Stern/Ring     Durchmesser, Winkel
 *   Kreis                  Durchmesser (von der Mitte aus)
 *
 * Getippt werden darf auch gerechnet: „100/3“, „2*(40+5)“, „12,5“. Eine Einheit dahinter gewinnt immer
 * („10mm“, „2cm“, „0.5in“, „1/2"“), sonst gilt die eingestellte Einheit. Kein eval – eigener kleiner Rechner.
 */
import { cmdLineNow, inputsOnly } from "./inputsOnly.ts";
export interface P { x: number; y: number }

export type FieldKind = "len" | "angle";
/** key = Übersetzungs-Schlüssel der Feld-Beschriftung */
export interface FieldSpec { key: string; kind: FieldKind }

const LEN_ANGLE: FieldSpec[] = [{ key: "typed.len", kind: "len" }, { key: "typed.angle", kind: "angle" }];
const W_H: FieldSpec[] = [{ key: "typed.w", kind: "len" }, { key: "typed.h", kind: "len" }];
const DIA_ANGLE: FieldSpec[] = [{ key: "typed.dia", kind: "len" }, { key: "typed.angle", kind: "angle" }];
const DIA: FieldSpec[] = [{ key: "typed.dia", kind: "len" }];

/** Welche Felder ein Werkzeug hat – null: kein Tippen möglich */
export function fieldsFor(tool: string): FieldSpec[] | null {
  switch (tool) {
    case "line": return LEN_ANGLE;
    case "rect": case "ellipse": case "slot": return W_H;
    case "polygon": case "star": case "ring": return DIA_ANGLE;
    case "circle": return DIA;
    default: return null;
  }
}

// ---------------------------------------------------------------------
// Kleiner Rechner: + - * / Klammern, Vorzeichen, Komma oder Punkt
// ---------------------------------------------------------------------

/** Rechenausdruck auswerten, NaN bei Fehler */
export const calc = (text: string): number => cmdLineNow(text, null, null, false).calc ?? NaN;

/** Getippte Länge -> Millimeter (NaN = keine Zahl). inch: eingestellte Einheit ist Zoll */
export const typedLen = (text: string, inch: boolean): number => cmdLineNow(text, null, null, inch).len ?? NaN;

/** Getippter Winkel in Grad (NaN = keine Zahl), „°“ dahinter erlaubt */
export const typedAngle = (text: string): number => cmdLineNow(text, null, null, false).angle ?? NaN;

// ---------------------------------------------------------------------
// Gesperrte Werte auf den Mauspunkt anwenden
// ---------------------------------------------------------------------

/** a = erstes Feld, b = zweites Feld. Längen schon in Zeichen-Einheiten, Winkel in Grad. Fehlt ein Wert, gilt die Maus */
export interface Lock { a?: number; b?: number }

/**
 * Den Punkt berechnen, den die Maus mit den getippten Werten ergibt.
 * from: letzter Linienpunkt bzw. Startpunkt (Ecke oder Mitte); fromCenter: Rechteck/Ellipse von der Mitte (Strg/Alt)
 */
export const lockPoint = (tool: string, from: P, mouse: P, lock: Lock, fromCenter = false): P =>
  inputsOnly<P>({ op: "lock", tool, from: { x: from.x, y: from.y }, mouse: { x: mouse.x, y: mouse.y }, a: lock.a ?? null, b: lock.b ?? null, fromCenter });
