// Helper for the tests (not a test itself): the cut order of laser and plasma, calculated only in Rust (cutorder.rs;
// in the app inside lasergcode.rs / plasmagcode.rs). Formerly src/cutOrder.ts.
/**
 * SCHNITT-REIHENFOLGE OPTIMIEREN (Laser, Plasma)
 *
 * Ziel: möglichst kurze Leerfahrten (G0) zwischen den Konturen einer Ebene / eines Schnitts.
 *
 *   1. Nächster Nachbar: vom aktuellen Punkt aus immer die Kontur, deren Einstieg am nächsten liegt.
 *   2. 2-opt: Stücke der Reihenfolge umdrehen, solange die Leerfahrten dadurch kürzer werden
 *      (mit Grenze für die Rechenmenge – bei sehr vielen Teilen wird früher aufgehört, das Ergebnis bleibt gültig).
 *      Die Grenze zählt Rechenschritte, nicht Zeit: dieselbe Zeichnung gibt auf jedem Rechner dieselbe Reihenfolge.
 *   3. Startpunkte: geschlossene Konturen ohne festen Start (Laser ohne Freischnitt/Haltestege)
 *      beginnen an dem Punkt, der zwischen Vorgänger und Nachfolger am günstigsten liegt.
 *
 * Feste Regeln, die nie gebrochen werden:
 *   - Was in einer geschlossenen Kontur liegt (Loch, Gravur, kleines Teil im Loch), kommt vor ihr –
 *     sonst fällt das Teil heraus, bevor es fertig ist. Gilt über beliebig viele Ebenen.
 *   - Einstiege mit Anfahrbahn / Einstichpunkt (Plasma, Laser-Freischnitt) bleiben, wo sie sind.
 *   - Ebenen- und Schnitt-Reihenfolge: es wird immer nur innerhalb EINER Ebene sortiert.
 *
 * Gerechnet wird nur in Rust (src-tauri/src/cutorder.rs), sofort als WebAssembly – der CAM-Teil im Fenster kann so
 * ohne Warten fragen. orientPts baut aus einem Schritt nur die Punktfolge (fürs Zeichnen der Bahn).
 */
import type { Pt } from "../src/shapeTransform.ts";
import "./rustGen.ts"; // loads the WebAssembly
import { rustNow } from "../src/wasm/rustNow.ts";

export interface CutItem {
  entry: Pt;            // Einstieg (Einstich / erster Punkt)
  exit: Pt;             // wo der Kopf danach steht
  pts: Pt[];            // Kontur (für "liegt in" und als mögliche Startpunkte)
  closed: boolean;      // geschlossen -> umschließt andere Konturen
  freeStart?: boolean;  // geschlossen und Start darf auf jeden Punkt der Kontur wandern
  reversible?: boolean; // offene Linie darf auch rückwärts gefahren werden
}

export interface CutStep {
  index: number;    // Index in der Eingabe-Liste
  reversed: boolean; // offene Linie rückwärts fahren
  start: number;    // freier Start: Index des Startpunkts in pts (sonst 0)
}

const TOL = 1e-6;
/**
 * Rechenschritte von 2-opt, die einer Millisekunde entsprechen (gemessen: Mac mit M-Prozessor, node).
 * Ein Schritt = ein geprüftes Paar (i, j); neu aufbauen nach einem Tausch zählt je Kontur einen Schritt.
 */
export const WORK_PER_MS = 25_000;

function orderNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("cut_order_parts", args);
  if (r === null) throw new Error(`cut_order_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}
const xy = (p: Pt) => ({ x: p.x, y: p.y });
const itemsJson = (items: CutItem[]) => items.map(it => ({ entry: xy(it.entry), exit: xy(it.exit), pts: it.pts.map(xy), closed: it.closed, freeStart: !!it.freeStart, reversible: !!it.reversible }));

/**
 * Reihenfolge für die Konturen einer Ebene. `from` = wo der Kopf vorher steht. `timeMs` begrenzt die Rechenmenge für
 * 2-opt (WORK_PER_MS je Millisekunde; das Ergebnis ist überall dasselbe). 0 = ohne 2-opt. Rechnet nur Rust (cutorder.rs).
 */
export const optimizeCutOrder = (items: CutItem[], from: Pt, timeMs = 150): CutStep[] =>
  orderNow({ op: "optimize", items: itemsJson(items), from: { x: from.x, y: from.y }, timeMs });

/** Leerweg einer Reihenfolge (mm) – rechnet nur Rust */
export const travelLength = (items: CutItem[], steps: CutStep[], from: Pt): number =>
  orderNow({ op: "travel", items: itemsJson(items), steps: steps.map(s => ({ index: s.index, reversed: s.reversed, start: s.start })), from: { x: from.x, y: from.y } });

/** Konturpunkte ab dem gewählten Start (geschlossen) bzw. rückwärts (offen) */
export function orientPts(it: CutItem, s: CutStep): Pt[] {
  if (it.freeStart && s.start > 0) {
    let loop = it.pts;
    if (loop.length > 1 && dist(loop[0], loop[loop.length - 1]) < TOL) loop = loop.slice(0, -1);
    return loop.slice(s.start).concat(loop.slice(0, s.start));
  }
  return s.reversed ? it.pts.slice().reverse() : it.pts;
}

/** Je Kontur: welche Konturen vorher fertig sein müssen (Innenteile vor dem Außenumriss) – rechnet nur Rust */
export const precedence = (items: CutItem[]): number[][] => orderNow({ op: "precedence", items: itemsJson(items) });

function dist(a: Pt, b: Pt): number {
  return Math.hypot(b.x - a.x, b.y - a.y);
}


/** Wärme verteilen beim Plasma: Reihenfolge der Schnitte weit auseinander (spread_order in plasmagcode.rs) */
export const spreadOrder = (items: CutItem[], from: Pt): number[] => orderNow({ op: "spread", items: itemsJson(items), from: { x: from.x, y: from.y } });
