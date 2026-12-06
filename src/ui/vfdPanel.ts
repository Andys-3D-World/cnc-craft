/**
 * FREQUENZUMRICHTER (VFD) per Modbus (Reiter "Maschine", nur Fräse)
 *
 * Eigene Verbindung neben der Maschine: RS-485 über einen USB-Adapter (Modbus RTU) oder
 * Netzwerk (Modbus TCP). Drehzahl setzen, vorwärts/rückwärts/stopp, Ist-Drehzahl und
 * Störungscode lesen (jede Sekunde, solange verbunden).
 * Die Register stehen in Profilen (vfd.rs); „Eigenes Profil“ lässt alle Register selbst eintragen.
 * Gespeichert unter cnc_craft_vfd (wird über settingsStore.ts mitgesichert).
 */
import { invoke } from "@tauri-apps/api/core";
import { t, T } from "../i18n/i18n";
import { listPorts } from "../machine";
import { vfdEsc as esc, vfdErr, vfdField, vfdPanelHtmlWith, vfdReg, vfdSetRpm, vfdStatusView } from "./vfdUi";
import { loadRustUi } from "../rustUi";

/** Fehler aus Rust (modbus.rs / vfd.rs) -> verständlicher Text (welcher Text: vfdUi.ts) */
function errText(e: unknown): string {
  const r = vfdErr(String(e));
  return "raw" in r ? r.raw : t(r.k, r.p);
}

/** Abschnitt im Reiter „Maschine“ – gebaut in Rust (vfdUi.ts) */
export function vfdPanelHtml(): string {
  return vfdPanelHtmlWith(t);
}

/** Der ganze Abschnitt läuft in Rust (src-ui/vfdw.rs, Einstellungen unter cnc_craft_vfd); die Befehle an den Umrichter
 *  gehen über invoke von hier (dieselben Tauri-Befehle). */
export function initVfdPanel(appendToConsole: (s: string) => void) {
  void loadRustUi().then(ui => ui!.vfd_init({
    t, T, log: appendToConsole, esc, errText, listPorts,
    invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
    reg: vfdReg, field: vfdField, setRpm: vfdSetRpm, statusView: vfdStatusView,
  }));
}
