/**
 * EINHEIT WÄHLEN: Millimeter oder Zoll – nur noch die Hülle. Der Ablauf (merken unter cnc_craft_unit, Knopf oben
 * rechts, Auswahl „Arbeitsfläche“, Meldungen nach dem Umschalten) ist in Rust (src-ui/unitset.rs). Gilt nur für
 * Anzeige und Eingabe: Projektdateien, G-Code und alles, was zur Maschine geht, bleiben in mm.
 */
import { getUnit, setUnit } from "./units";
import { initUnitFields } from "./unitFields";
import { t, currentLanguage } from "./i18n/i18n";
import { rustUiNow } from "./rustUi";

/** Beim Start, bevor die Oberfläche gebaut wird: gespeicherte Einheit einstellen */
export function initUnits() {
  rustUiNow()?.units_init({ getUnit, setUnit, initUnitFields, t, currentLanguage });
}

/** Knopf oben rechts: zeigt die Einheit, Klick schaltet um */
export function initUnitButton(btn: HTMLElement | null) {
  rustUiNow()?.unit_button_init(btn ?? undefined);
}
