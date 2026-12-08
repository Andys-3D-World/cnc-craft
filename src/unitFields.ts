/**
 * ZAHLENFELDER IN ZOLL – nur noch die Hülle; die Schicht selbst ist in Rust (src-ui/unitfld.rs)
 *
 * Alle Felder im Programm rechnen in Millimetern, und das bleibt so. Ist Zoll gewählt, setzt sich diese Schicht
 * vor die Längen-Felder: Du siehst und tippst Zoll, der übrige Code liest und schreibt über `feld.value` weiter
 * Millimeter. So muss keine der vielen Stellen selbst umrechnen – und es kann keine vergessen, zurückzurechnen.
 *
 * Im mm-Modus ist die Schicht komplett aus: kein Feld wird angefasst, nichts wird beobachtet.
 *
 * Welche Felder?
 *   - `data-unit="mm"` / `"mm/min"` / `"mm/s"` am Feld: ausdrücklich eine Länge / ein Vorschub / eine Geschwindigkeit
 *   - ohne Angabe: ein Zahlenfeld, in dessen Zeile (label, .prop-row, .dlg-row, .te-row, .dlg-num) genau eine
 *     Einheit steht – "(mm)", "(mm/min)" oder ein eigenes Element mit nur "mm" – und sonst kein Zahlenfeld
 *   - `data-unit="none"`: ausdrücklich keine Länge (Anzahl, Winkel, Prozent …)
 *   - `data-unit-scope="none"` an einem Bereich: dort wird nichts umgestellt (z. B. die $$-Liste der Steuerung)
 *
 * Sicherheitsregel: Feld und Beschriftung werden zusammen umgestellt oder gar nicht. Steht in der Zeile eine Einheit,
 * die nicht mit umgestellt werden kann (weil dort noch ein anderes Zahlenfeld steht), bleibt das Feld in mm.
 *
 * Genauigkeit: der mm-Wert bleibt unverändert im Feld gespeichert, angezeigt wird er mit 4 Stellen in Zoll.
 * Hin- und Herschalten ändert deshalb nichts. Getippt werden kann auch "1/4", "1 1/2", "0.25in" oder "6mm".
 */
import {
  getUnit, onUnitChange, mmToField, mmText, inchStep, unitLabel, labelKind, MM_PER_IN, UNIT_KINDS
} from "./units";
import { rustNow } from "./wasm/rustNow";
import { rustUiNow } from "./rustUi";

/** Einmal beim Start aufrufen: stellt die Felder um, sobald Zoll gewählt ist */
export function initUnitFields() {
  rustUiNow()?.unit_fields_init({ getUnit, onUnitChange, mmToField, mmText, inchStep, unitLabel, labelKind, MM_PER_IN, UNIT_KINDS, rustNow });
}
