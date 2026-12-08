/**
 * ANTASTEN / WERKZEUGLÄNGE (Reiter "Maschine", nur Fräse mit GRBL/grblHAL)
 *
 *  - Tasterplatte: Platte aufs Werkstück, Klemme an den Fräser → Z fährt langsam runter, bis Kontakt,
 *    dann Z = Plattendicke. Danach etwas hoch.
 *  - Werkzeuglängensensor (fester Platz am Bett): fährt erst hoch, dann zum Sensor (Maschinenkoordinaten),
 *    tastet an und setzt Z so, dass Z = 0 wieder auf der Werkstück-Oberseite liegt:
 *        Z beim Kontakt = Höhe des Messpunkts über dem Bett − Materialstärke
 *    (Z = 0 auf dem Bett statt auf dem Material: Materialstärke 0.)
 *
 * Antasten in zwei Schritten (schnell suchen, 2 mm zurück, langsam genau messen) – in der Software mit Jog-Fahrten
 * und Entprellung statt G38.2 (siehe probeDown: das Arduino-CNC-Shield fängt beim Fahren ständig Störimpulse ein,
 * G38.2 hält bei jedem an). Alle Fahrten RELATIV: das Ziel hängt so nicht an der gemeldeten Werkstück-Position
 * (GRBL schickt den Versatz WCO nur ab und zu, ein veralteter Wert ließ Z nach oben fahren).
 *
 * Wächter (während des ganzen Ablaufs, alle 40 ms):
 *   - Taster meldet Kontakt (Pn:P), die Maschine fährt aber weiter → sofort Halt (!) + Reset
 *     (bei Eilfahrten hoch/zum Sensor reagiert GRBL selbst nicht auf den Taster; oder das Board wertet ihn nicht aus)
 *   - beim Antasten fährt Z nach OBEN statt nach unten → sofort Halt + Reset (Z-Richtung $3 falsch?)
 * Live-Anzeige „Taster: offen / Kontakt“ im Abschnitt – so sieht man vorher, ob das Board den Taster überhaupt sieht.
 *
 * Abläufe: src-ui/probeh.rs. Oberfläche abtasten (Höhenkarte, heightMap.ts): Raster ab der aktuellen Position (vorne links), Punkt für Punkt
 * mit derselben Zwei-Stufen-Messung. Nach jedem Punkt um „Abstand“ hoch, dann relativ zum nächsten Punkt (Schlangenlinie).
 * Vor der Rückfahrt zum ersten Punkt über den höchsten gemessenen Punkt. Beim Senden gleicht machineStream.ts Z aus.
 */
import { t } from "../i18n/i18n";
import { macroRunning } from "../macroRun";
import { machine, MACHINE_EVENT, canCommand } from "../machine";
import { getHeightMap, setHeightMap, setHeightMapEnabled, heightMapEnabled, heightRange, HEIGHTMAP_CHANGED } from "../heightMap";
import { probeSettings, saveProbe, LIFT_MAX, setProbeLog, step, settled, guard, startGuard, stopGuard,
  freshStatus, touchAt, touch, liftUp, preLift, sendG90Quiet } from "../probe";
import { initXyProbe, xyProbeHtml } from "./xyProbePanel";
import { toolChangeSettingsHtml, initToolChangeSettings, toolChangeBusy } from "./toolChangeDialog";
import { smallStart } from "../rustSmallPaint";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

const MAP_MAX = 20;        // höchstens 20 × 20 Punkte


// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function probePanelHtml(): string {
  return panelHtml("probePanel", t, { xyProbe: xyProbeHtml(), tcSettings: toolChangeSettingsHtml() });
}

/**
 * src-ui/probew.rs verbindet den Abschnitt (Felder, Prüfen, Bestätigen, Knöpfe, Taster-Anzeige, Höhenkarten-Bild).
 * Die Abläufe (Wächter-Hülle, Tasterplatte, Sensor, Höhenkarte) sind in src-ui/probeh.rs; die einzelnen Fahrten,
 * der Wächter und der Stopp bleiben in probe.ts.
 */
export function initProbePanel(log: (s: string) => void) {
  void loadRustUi().then(ui => {
    setProbeLog(log);
    ui!.probe_init({
      t, log, machine, MACHINE_EVENT, HEIGHTMAP_CHANGED, LIFT_MAX, MAP_MAX, probeSettings, saveProbe, canCommand, macroRunning, toolChangeBusy,
      initToolChangeSettings, initXyProbe, getHeightMap, setHeightMap, setHeightMapEnabled, heightMapEnabled, heightRange, smallStart,
      confirm: (s: string) => window.confirm(s),
      guarded: (what: () => Promise<boolean>) => ui!.probe_guarded(PH, what, log),
      plateSeq: () => ui!.probe_plate(PH, log),
      sensorSeq: (z: number) => ui!.probe_sensor(PH, z, log),
      mapSeq: (nx: number, ny: number, dx: number, dy: number, hop: number, cancelled: () => boolean) => ui!.probe_map(PH, nx, ny, dx, dy, hop, cancelled, log),
    });
  });
}

// was die Abläufe in Rust (src-ui/probeh.rs) brauchen
const PH = {
  t, machine, guard, probeSettings, step, settled, startGuard, stopGuard, freshStatus, touchAt, touch, liftUp, preLift, sendG90Quiet,
  setHeightMap, setHeightMapEnabled, heightRange,
};
