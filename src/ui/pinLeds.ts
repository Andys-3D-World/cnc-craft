/**
 * EINGANGS-ANZEIGE (Reiter "Maschine" → Status)
 * Ablauf (Lämpchen, Endschalter-Test, Freigeben/F11, Marlin M119) läuft in Rust: src-ui/pinh.rs.
 * Gesendet wird nur über send/sendAndWait/realtime aus machine.ts.
 *
 * Für jeden Eingang ein Lämpchen: grün = frei, rot = ausgelöst, grau = unbekannt/offline.
 *   Zeile 1: Endschalter X, Y, Z (A/B/C, sobald das Board sie meldet) und Taster/WLS
 *   Zeile 2: Tür, Halt, Start, Reset, Not-Aus (Not-Aus und Motor-Meldungen nur bei grblHAL/FluidNC
 *            oder sobald sie einmal gemeldet wurden)
 *
 * Quelle: Feld "Pn:" im GRBL-Statusbericht. GRBL lässt es weg, wenn nichts ausgelöst ist –
 * dann ist alles grün. Buchstaben (GRBL 1.1 / grblHAL):
 *   X Y Z A B C U V W  Endschalter   P Taster   O Taster abgesteckt (grblHAL)
 *   D Tür   H Halt   S Start   R Reset   E Not-Aus   M Motor-Warnung   F Motor-Fehler
 * Ein Werkzeuglängensensor (WLS) hängt bei GRBL am Taster-Eingang – er erscheint als "P".
 *
 * Marlin meldet Endschalter nur auf Anfrage: Knopf "M119", die Antwortzeilen
 * ("x_min: TRIGGERED", "z_probe: open" …) werden ausgewertet.
 * Wechsel (frei ↔ ausgelöst) wird in der Konsole gemeldet – praktisch zum Testen der Schalter.
 *
 * Endschalter testen (GRBL): Mit harten Endschaltern ($21=1) löst JEDER Druck auf einen Endschalter sofort
 * Alarm 1 aus – auch im Stillstand (Schutzfunktion von GRBL). Der Testmodus schaltet $21 kurz aus, die
 * Lämpchen zeigen jeden Schalter, „Test beenden“ schaltet $21 wieder ein. Bricht die Verbindung im Test ab,
 * wird $21=1 beim nächsten Verbinden mit demselben Anschluss automatisch zurückgesetzt (KEY_TEST).
 *
 * Freigeben (🔓 / F11, wie in Estlcam): Reset (Strg-X), dann $X. Nach einem Endschalter-Alarm nimmt GRBL $X erst
 * nach einem Reset an – deshalb ging „Entsperren“ allein oft nicht. Ist danach noch ein Endschalter gedrückt,
 * werden die harten Endschalter ($21) kurz ausgeschaltet, damit man vom Schalter wegfahren kann. Sobald alle
 * Endschalter frei sind und die Maschine steht, schaltet $21 von selbst wieder ein (bei Verbindungsabbruch über KEY_TEST).
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, send, sendAndWait, errorText, realtime, RT } from "../machine";
import { loadRustUi, rustUiNow } from "../rustUi";
import { panelHtml } from "./panelTpl";

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function pinLedsHtml(): string {
  return panelHtml("pinLeds", t);
}

const H = { t, machine, MACHINE_EVENT, send, sendAndWait, errorText, realtime, RT };

let releaseFn: () => Promise<void> = async () => { /* noch nicht bereit */ };
/** Maschine freigeben (Knopf 🔓 und Taste F11) */
export function releaseMachine(): Promise<void> { return releaseFn(); }

export function initPinLeds(log: (s: string) => void) {
  const start = (ui: any) => { releaseFn = ui.pin_init(H, log); };
  const now = rustUiNow();
  if (now) start(now);
  else void loadRustUi().then(ui => start(ui!));
}
