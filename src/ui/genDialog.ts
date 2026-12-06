/**
 * GEMEINSAMES LAYOUT DER GENERATOR-FENSTER
 *
 * Jeder Generator baut sein Fenster selbst (Felder links, Vorschau rechts). Diese Funktion ordnet das fertige Fenster
 * einheitlich an: gleiche Größe, Titel oben, Felder links scrollen für sich, die Vorschau bleibt stehen und nutzt den
 * freien Platz, Knöpfe immer sichtbar unten rechts. Knoten werden nur verschoben, IDs und Ereignisse bleiben erhalten.
 *
 * Tasten: Enter in einem Eingabefeld = OK (nicht im Mehrzeilen-Feld, nicht auf einem Knopf), Esc = Abbrechen.
 * Klick neben das Fenster schließt es nicht: Eingaben gehen so nicht versehentlich verloren.
 */
import { t } from "../i18n/i18n";
import { rustUiNow } from "../rustUi";

/** Anordnen und Vorlagen macht src-ui/gendlgw.rs */

/**
 * Wie polishGenDialog, aber auch für Fenster, die erst gleich erscheinen (die Fenster in Rust, src-ui, werden nach dem
 * Laden des Rust-Teils gebaut): fehlt das Fenster noch, wird es angeordnet, sobald es da ist (höchstens 3 s warten).
 * then: danach noch etwas am Fenster tun (z. B. „– bearbeiten“ an den Titel)
 */
export function polishGenDialogSoon(label: "new" | "edit" = "new", then?: (box: HTMLElement) => void) {
  rustUiNow()!.gen_dialog_polish_soon({ t }, label, then);
}

/** true = das oberste Fenster ist ein Generator-Fenster und jetzt angeordnet */
export function polishGenDialog(label: "new" | "edit" = "new"): boolean {
  return rustUiNow()!.gen_dialog_polish({ t }, label);
}
