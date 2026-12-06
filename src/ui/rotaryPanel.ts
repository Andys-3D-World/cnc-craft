/**
 * DREHACHSE – Bedienung (Reiter „Fräsen“/„Lasern“, nicht Plasma) und 3D-Vorschau auf dem Zylinder
 *
 * Abschnitt „Drehachse (Rotary)“: an/aus, Lage (entlang X oder Y), Drehrichtung, Anschluss (Y/X oder A), Art (Rollen/Futter), Durchmesser,
 * Rollen-Durchmesser, Y-Weg pro Umdrehung und „3D-Vorschau“. Rollen gibt es nur beim Laser (Fräse: Futter).
 * Den Abschnitt verdrahtet src-ui/rotaryw.rs.
 * Die 3D-Vorschau (ui/view3dDialog.ts) wickelt die Zeichnung im Aussehen der Materialansicht um einen
 * Zylinder mit dem eingestellten Durchmesser – frei drehbar mit der Maus.
 */
import { t } from "../i18n/i18n";
import { rotary, setRotary, circumference, rotaryCheck } from "../rotary";
import { isPrism } from "../rotaryStock";
import { openView3D } from "./view3dDialog";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function rotarySectionHtml(): string {
  return panelHtml("rotarySection", t);
}

export function initRotaryPanel(redraw: () => void) {
  const host = { rotary, set: setRotary, t: (k: string, v?: Record<string, string | number>) => t(k, v), circumference: () => circumference(),
    check: () => rotaryCheck(), isPrism, preview: openRotaryPreview, redraw };
  void loadRustUi().then(ui => ui!.rotary_panel_init(host));
}

/** 3D-Vorschau: die Zeichnung auf dem runden Teil, frei drehbar */
export function openRotaryPreview() { openView3D("cylinder"); }
