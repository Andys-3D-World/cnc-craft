/**
 * Koordinatensystem G54–G59 im Reiter „Maschine“: Auswahl (zeigt, was die Steuerung wirklich meldet)
 * und „Nullpunkt hier“. Gesperrt während Job, Antasten, Werkzeugwechsel und Alarm. Nur GRBL-Familie.
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, send } from "../machine";
import { zeroCommand, type Wcs } from "../wcs";
import { initWcsSync, selectWcs, wcsLocked } from "../wcsSync";
import { panelHtml } from "./panelTpl";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function wcsRowHtml(): string {
  return panelHtml("wcsRow", t);
}

export function initWcsPanel(logFn: (s: string) => void) {
  initWcsSync(logFn);
  // Schalter „Rust“: Sperren und Anzeigen verdrahtet src-ui/panelsw.rs; Wechseln und „Nullpunkt hier“ senden weiter von hier
  if (options.rust2d) {
    const host = {
      machine, locked: () => wcsLocked(), select: (w: Wcs) => selectWcs(w), event: MACHINE_EVENT,
      zero: () => { send(zeroCommand("XYZ")).catch(e => logFn(`${t("log.error")} ${e}`)); },
    };
    void loadRustUi().then(ui => ui?.wcs_panel_init ? ui.wcs_panel_init(host) : initWcsPanelTs(logFn));
    return;
  }
  initWcsPanelTs(logFn);
}

function initWcsPanelTs(logFn: (s: string) => void) {
  const sel = document.getElementById("m-wcs-sel") as HTMLSelectElement | null;
  const zero = document.getElementById("m-wcs-zero") as HTMLButtonElement | null;
  if (!sel || !zero) return;
  const update = () => {
    const locked = wcsLocked();
    sel.disabled = locked;
    zero.disabled = locked;
    if (document.activeElement !== sel || locked) sel.value = machine.connected ? machine.wcs : "";
  };
  sel.addEventListener("change", async () => {
    const w = sel.value as Wcs;
    if (w) await selectWcs(w);
    sel.value = machine.wcs;
    sel.blur();
  });
  zero.addEventListener("click", () => {
    if (wcsLocked()) return;
    send(zeroCommand("XYZ")).catch(e => logFn(`${t("log.error")} ${e}`));
  });
  window.addEventListener(MACHINE_EVENT, update);
  update();
}
