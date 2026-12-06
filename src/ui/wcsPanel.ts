/**
 * Koordinatensystem G54–G59 im Reiter „Maschine“: Auswahl (zeigt, was die Steuerung wirklich meldet)
 * und „Nullpunkt hier“. Gesperrt während Job, Antasten, Werkzeugwechsel und Alarm. Nur GRBL-Familie.
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, send } from "../machine";
import { zeroCommand, type Wcs } from "../wcs";
import { initWcsSync, selectWcs, wcsLocked } from "../wcsSync";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function wcsRowHtml(): string {
  return panelHtml("wcsRow", t);
}

export function initWcsPanel(logFn: (s: string) => void) {
  initWcsSync(logFn);
  // Sperren und Anzeigen verdrahtet src-ui/panelsw.rs; Wechseln und „Nullpunkt hier“ senden weiter von hier
  const host = {
    machine, locked: () => wcsLocked(), select: (w: Wcs) => selectWcs(w), event: MACHINE_EVENT,
    zero: () => { send(zeroCommand("XYZ")).catch(e => logFn(`${t("log.error")} ${e}`)); },
  };
  void loadRustUi().then(ui => ui!.wcs_panel_init(host));
}
