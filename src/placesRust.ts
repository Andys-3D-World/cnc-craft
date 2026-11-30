/**
 * SPANNPLÄTZE IN RUST (src-tauri/src/places.rs, im Fenster als WebAssembly)
 *
 * Beim Speichern der Liste und beim Anzeigen und Setzen im Spannplatz-Bereich rechnen Rust und das Fenster beide; Rusts
 * Antwort gilt nur, wenn sie gleich ist (sureNow). Ohne WebAssembly rechnet das Fenster allein.
 */
import { sureNow } from "./wasm/rustNow.ts";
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

/** Liste sauber machen: Rust und Fenster beide, Rusts Liste gilt nur, wenn sie gleich ist */
export function cleanNow(raw: unknown): Place[] {
  try { return sureNow("places_check", { job: { op: "clean", raw } }, () => cleanPlaces(raw), "cleanPlaces"); }
  catch { return cleanPlaces(raw); } // nicht als JSON darstellbar
}

/**
 * Alles für den gewählten Platz auf einmal (Ecken, Nullpunkt, G10-Befehl, Abweichung, Backen, Sperrgrund):
 * Rust und Fenster rechnen beide, Rusts Antwort gilt nur, wenn sie gleich ist – der G10-Befehl verstellt den Nullpunkt.
 */
export function placesNow(place: Place, stock: Rect, current: XY, mpos: XY, block: BlockIn): ReturnType<typeof placesCalc> {
  return sureNow("places_check", { job: { op: "calc", place, stock, current, mpos, block } }, () => placesCalc(place, stock, current, mpos, block), "places");
}
