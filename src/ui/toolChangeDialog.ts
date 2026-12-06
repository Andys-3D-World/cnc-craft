/**
 * WERKZEUGWECHSEL – Einstellungen (im Abschnitt „Antasten“) und das Ablauf-Fenster
 *
 * Das Fenster schwebt unten rechts und sperrt die Oberfläche NICHT: man kann währenddessen joggen
 * (z. B. Z bis knapp über die Tastplatte). Es zeigt den Zustand aus toolChange.ts (tc.state) und schickt
 * nur Antworten zurück (tcAnswer, tcAbort …) – den Ablauf selbst steuert toolChange.ts.
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT } from "../machine";
import { probeSettings as s, saveProbe } from "../probe";
import { openMagazine } from "./magazineDialog";
import { tcFloatHtml } from "./toolChangeHtml";
import { tc, onToolChange, tcAnswer, tcAbort, tcClose, tcManualPlate, tcManualResume, tcWaiting,
  measureReference, toolLabel, toolChangeBusy, initToolChange } from "../toolChange";
import { panelHtml } from "./panelTpl";
import { rustUiNow } from "../rustUi";

export { toolChangeBusy };

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function toolChangeSettingsHtml(): string {
  return panelHtml("tcSettings", t);
}

/** Einstellungen und Ablauf-Fenster laufen in Rust (src-ui/tcdlgw.rs). Den Ablauf (fahren, senden)
 *  steuert weiter toolChange.ts – Rust schickt nur die Antworten zurück. */
export function initToolChangeSettings(log: (s: string) => void) {
  initToolChange(log);
  rustUiNow()!.tc_settings_init({
    t, log, machine, MACHINE_EVENT, s, saveProbe, tc, onToolChange, tcAnswer, tcAbort, tcClose, tcManualPlate, tcManualResume,
    tcWaiting, measureReference, toolLabel, toolChangeBusy, openMagazine, floatHtml: tcFloatHtml, confirm: (q: string) => window.confirm(q),
  });
}
