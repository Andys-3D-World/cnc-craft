/**
 * ANSCHLUSSPLAN (Reiter „Anschlüsse“)
 *
 * Board aus der Liste wählen (wie beim Board-Flashen, nach Hersteller gruppiert), dann ein Bauteil
 * (Netzteil, Motoren, Endschalter, Taster/WLS, Laser, Spindel, Plasma, Luft, Not-Aus, Tür):
 *   - Zeichnung: Board mit Steckern + Bauteile mit farbigen Drähten an die richtigen Pins
 *   - Einsteiger: Schritt-für-Schritt-Anleitung, Warnungen, was danach einzustellen ist
 *   - Profi: Pin-Tabelle (Beschriftung, Controller-Pin, Funktion) + technische Hinweise
 *   - Übersicht: alle Stecker farbig nach Bauteil, Klick wählt das Bauteil
 * Die Zeichnung zoomt automatisch auf Board + Bauteile.
 * Die ganze Seite (Plan, Klicks, gemerkte Wahl) läuft in Rust (src-ui/wiringpw.rs); Daten: src/wiring/boards.ts
 */
import { t } from "../i18n/i18n";
import { BOARDS, COMPS, OPTIONAL_COMPS, getBoard, sensorHookup } from "../wiring/boards";
import { DRIVERS, getDriver, msFor } from "../wiring/drivers";
import { loadRustUi } from "../rustUi";

/** die Board- und Treiber-Daten gehen roh an Rust */
export function initWiringPage() {
  void loadRustUi().then(ui => ui!.wiring_init({
    t, boards: BOARDS, comps: COMPS, optional: OPTIONAL_COMPS, drivers: DRIVERS, getBoard, sensorHookup, getDriver, msFor,
  }));
}
