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
 * Alles läuft in Rust: die Seite in src-ui/wiringpw.rs, die Boards und ihre Pläne in src-ui/boards.rs
 */
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";

export function initWiringPage() {
  void loadRustUi().then(ui => ui!.wiring_init({ t }));
}
