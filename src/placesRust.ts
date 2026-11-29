/**
 * SPANNPLÄTZE GEGEN RUST PRÜFEN (src-tauri/src/places.rs)
 *
 * Beim Laden und Speichern der Liste prüft Rust die Einträge ein zweites Mal; beim Anzeigen im Spannplatz-Fenster rechnet
 * es Ecken, Nullpunkt, den Text des G10-Befehls, die Abweichung, die Backen und den Sperrgrund nach. Das Fenster
 * vergleicht. Benutzt und gesendet wird weiter, was das Fenster rechnet; der Vergleich wartet auf nichts.
 */
import { checkImport, importInApp } from "./importers/importRust.ts";
import { CORNERS, cleanPlaces, cornerPoint, jaws, placeFromZero, zeroBlocked, zeroCommandFor, zeroFor, zeroOffset, type Place, type Rect, type XY } from "./places.ts";

type BlockIn = Parameters<typeof zeroBlocked>[0];

/** Antwort wie `places::run` für { op: "calc" } */
export function placesCalc(place: Place, stock: Rect, current: XY, mpos: XY, block: BlockIn) {
  const zero = zeroFor(place, stock);
  return JSON.parse(JSON.stringify({
    corners: CORNERS.map(c => cornerPoint(stock, c)), zero, back: CORNERS.map(c => placeFromZero(current, stock, c)),
    command: zeroCommandFor(mpos, zero), offset: zeroOffset(current, zero), jaws: jaws(place, stock), blocked: zeroBlocked(block)
  }));
}

/** Liste aus dem Speicher (raw) und was cleanPlaces daraus gemacht hat */
export function checkPlacesClean(raw: unknown) {
  if (!importInApp()) return;
  try { checkImport("places_check", { job: { op: "clean", raw } }, JSON.parse(JSON.stringify(cleanPlaces(raw)))); } catch { /* nicht als JSON darstellbar */ }
}

let last = 0;
/** Rechnung für den gewählten Platz (höchstens alle 2 Sekunden) */
export function checkPlacesCalc(place: Place, stock: Rect, current: XY, mpos: XY, block: BlockIn) {
  if (!importInApp()) return;
  const now = Date.now();
  if (now - last < 2000) return;
  last = now;
  checkImport("places_check", { job: { op: "calc", place, stock, current, mpos, block } }, placesCalc(place, stock, current, mpos, block));
}
