/**
 * KAMERA AM MASCHINENKOPF: Fadenkreuz, Offset messen, Nullpunkt setzen – der ganze Teil läuft in Rust (src-ui/camzerow.rs).
 * Hier bleibt nur, was Rust über host ruft: Senden, Stopp-Zähler, Kamera-Einstellungen und die Rechnungen (cameraOffset.ts).
 *
 * Sicherheit:
 *   - Standard ist der Nullpunkt OHNE Fahrt (G10 L20 P0 mit −Offset). Mit Fahrt nur nach Bestätigung mit genauem Weg:
 *     erst Z hoch, dann X/Y als Jog; danach wird geprüft, ob der Kopf wirklich am Ziel steht. Sonst kein Nullpunkt.
 *   - Gesperrt bei Job, Alarm, Antasten, Werkzeugwechsel, Makro, nicht verbunden und außerhalb der GRBL-Familie.
 *   - Immer aktives System (P0), nie G92, nie Z.
 */
import { t } from "../i18n/i18n";
import { activeMachineId, machine, MACHINE_EVENT, realtime, RT, sendAndWait } from "../machine";
import { macroRunning } from "../macroRun";
import { freshStatus, probeRunning } from "../probe";
import { toolChangeBusy } from "../toolChange";
import { cam, saveCam, setStatus } from "./camera";
import { camNow, drivePlanInRust, topZSettings } from "./cameraOffsetRust";
import { stopCount } from "../stopSignal";
import { crosshairToPixel, pixelToCrosshair, zeroBlockReason } from "./cameraOffset";
import { rustUiNow } from "../rustUi";

let log: (s: string) => void = () => {};
/** der Rust-Teil (src-ui/camzerow.rs), sobald geladen */
let rz: any = null;

function zeroHost() {
  return {
    t, log: (s: string) => log(s), machine, cam, saveCam, setStatus, activeMachineId, sendAndWait, freshStatus, stopCount,
    jogCancel: () => realtime(RT.jogCancel),
    busy: () => toolChangeBusy() || probeRunning() || macroRunning(),
    blockReason: zeroBlockReason,
    camNow: (c: unknown[]) => camNow(c),
    topZ: () => topZSettings(machine.settings),
    drivePlan: drivePlanInRust,
    toPixel: crosshairToPixel,
    toCentre: pixelToCrosshair
  };
}

const $ = (id: string) => document.getElementById(id);

// ---------------------------------------------------------------------
// Fadenkreuz und Bedienfeld im Kamerafenster
// ---------------------------------------------------------------------

export function crosshairHtml(): string {
  return rz.camz_crosshair_html();
}

export function positionCrosshair() {
  rz?.camz_position();
}

export function stopCrosshairAdjust() {
  rz?.camz_stop_adjust();
}

export function zeroPanelHtml(): string {
  return rz.camz_panel_html();
}

/** Knöpfe verbinden (bei jedem Neuaufbau des Fensters) */
export function wireCameraZero() {
  rz?.camz_wire();
}

/** Anzeige an den Maschinen-Zustand anpassen (läuft bei jedem Statusbericht, also nur leichte Änderungen) */
export function syncCameraZero() {
  rz?.camz_sync();
}

export function initCameraZero(logFn: (s: string) => void) {
  log = logFn;
  // main.ts hat die Rust-Oberfläche schon geladen: sofort verbinden (dann sind auch die Fenster-Texte gleich da)
  rz = rustUiNow();
  rz?.camz_init(zeroHost());
  window.addEventListener(MACHINE_EVENT, () => {
    if ($("cam-win")?.style.display !== "none") syncCameraZero();
  });
}
