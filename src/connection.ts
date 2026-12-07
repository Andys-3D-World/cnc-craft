/**
 * VERBINDUNG & BEDIENUNG (Reiter "Maschine")
 *
 *  - Ports mit Chip-Erkennung auflisten (CH340, CP210x, ESP32-S3 USB …)
 *  - Netzwerk-Suche 📡 (wie der IP-Finder in OpenBuilds): findet FluidNC, grblHAL, MKS DLC32 … im WLAN
 *  - Verbinden / Trennen, Firmware-Anzeige (GRBL, grblHAL, FluidNC, Grbl_ESP32 …)
 *  - echte Position (Werkstück- und Maschinenkoordinaten) aus dem Statusbericht
 *  - Status-Anzeige (Bereit, Läuft, Angehalten, Alarm …) mit Alarm-Erklärung
 *  - Entsperren ($X), Referenzfahrt ($H), Reset, Nullpunkt setzen / anfahren
 *  - Overrides (Vorschub, Spindel/Laser, Eilgang) – wirken sofort, auch während des Jobs
 *    (Spindel an/aus, Laser-Testschuss, THC und Schieberegler: ui/spindlePanel.ts)
 *  - Manuelles Fahren ($J=…) und Konsole
 * Ohne Maschine läuft alles im Demo-Modus (Position wird nur angezeigt).
 *
 * Das alles läuft in Rust (src-ui/connw.rs). Hier bleibt nur, was anhält – Reset, Jog-Abbruch (Mitte), Loslassen beim
 * Halte-Fahren und „Alle stoppen“: die warten nie auf Rust.
 */
import { isLathe } from "./machineMode";
import { state } from "./main";
import { zeroCommand } from "./wcs";
import { noteManualLine } from "./wcsSync";
import { liveMachinePos } from "./render";
import { handleJogClick } from "./jogSimulator";
import { clampJog, jogBed } from "./jogLimit";
import { abortProbe, probeRunning } from "./probe";
import { holdPress, holdRelease, holdJogStop, travelEnv } from "./holdJog";
import { normalizePrefs, setLevelFeed, holdSupported, dirFromCmd, travelBox, clampAxis } from "./holdJogLogic";
import { jogNow, prefsOk } from "./jogRulesRust";
import { bedSizeMm } from "./editor/editorState";
import { t } from "./i18n/i18n";
import {
  machine, MACHINE_EVENT, RT, listPorts, connect, connectMarlin, connectRuida, connectK40, k40Count, disconnect, send, sendAndWait, realtime,
  alarmText, canCommand, fmtBuildDate, netScan,
  machineSlots, selectMachine, newMachineSlot, stopAllMachines, connectedCount, echoSettingReply, activeMachineId
} from "./machine";
import { streamState } from "./machineStream";
import { askChoice } from "./ui/unsavedDialog";
import { autoHomeStep } from "./connectHome";
import { isRuidaMachine, isMarlinMachine, isK40Machine, currentMachine } from "./ui/machineWizard";
import { openWifiSetup, wifiFirmware } from "./ui/wifiSetup";
import { openPortScanDialog } from "./ui/portScanDialog";
import { analyze, isDefaultHost } from "./wifiCodec";
import { chipHint, k40OptsHtml, netFindHtml, portOptsHtml, slotStateClass, slotsHtml } from "./ui/connListHtml";
import { releaseMachine } from "./ui/pinLeds";
import { fmtLen, fmtFeed, isInch, unitName, jogStepsMm, jogStepLabels, jogStepIndex } from "./units";
import { rustUiNow } from "./rustUi";

export function initConnection(appendToConsole: (text: string) => void) {
  const $ = (id: string) => document.getElementById(id);
  rustUiNow()?.conn_init({
    t, log: appendToConsole, state, machine, MACHINE_EVENT, RT, streamState, liveMachinePos,
    listPorts, connect, connectMarlin, connectRuida, connectK40, k40Count, disconnect, send, sendAndWait, realtime,
    alarmText, canCommand, fmtBuildDate, netScan, machineSlots, selectMachine, newMachineSlot, connectedCount, echoSettingReply,
    activeMachineId, isLathe, zeroCommand, noteManualLine, handleJogClick, clampJog, jogBed, probeRunning, holdPress, holdRelease,
    travelEnv, normalizePrefs, setLevelFeed, holdSupported, dirFromCmd, travelBox, clampAxis, jogNow, prefsOk, bedSizeMm,
    askChoice, autoHomeStep, isRuidaMachine, isMarlinMachine, isK40Machine, currentMachine, openWifiSetup, wifiFirmware,
    openPortScanDialog, analyze, isDefaultHost, chipHint, k40OptsHtml, netFindHtml, portOptsHtml, slotStateClass, slotsHtml,
    releaseMachine, fmtLen, fmtFeed, isInch, unitName, jogStepsMm, jogStepLabels, jogStepIndex,
  });

  // ---------------- Was anhält, bleibt hier ----------------
  // Reset (Strg-X)
  $("m-reset")?.addEventListener("click", async () => {
    if (!machine.connected) { appendToConsole(t("conn.connectFirst")); return; }
    try { appendToConsole("> Ctrl-X (Reset)"); await realtime(RT.reset); }
    catch (e) { appendToConsole(`${t("log.error")} ${t("m.why." + String(e)) !== "m.why." + String(e) ? t("m.why." + String(e)) : String(e)}`); }
  });
  // Halte-Fahren: Maus raus, Maustaste los, Berührung abgebrochen, Kontextmenü, Taste los, Fokus weg – sofort anhalten
  document.querySelectorAll<HTMLElement>(".btn-jog[data-cmd]").forEach(btn => {
    for (const ev of ["pointerup", "pointerleave", "pointercancel", "lostpointercapture", "contextmenu"]) btn.addEventListener(ev, () => holdRelease());
    btn.addEventListener("keyup", (e: KeyboardEvent) => { if (e.key === " " || e.key === "Enter") holdRelease(); });
    btn.addEventListener("blur", () => holdRelease());
  });
  // Mitte: Joggen sofort abbrechen
  $("jog-home")?.addEventListener("click", async () => {
    holdJogStop();
    if (probeRunning()) abortProbe(true); // der ganze Antast-Ablauf, nicht nur diese Fahrt
    if (machine.connected) { await realtime(RT.jogCancel).catch(() => {}); appendToConsole(t("m.jogCancelled")); }
  });
  // „Alle stoppen“ in der Maschinen-Liste (die Liste selbst baut Rust immer neu)
  $("m-slots")?.addEventListener("click", async (e: Event) => {
    if (!(e.target as Element | null)?.closest?.("#m-stop-all")) return;
    holdJogStop();
    const k = await stopAllMachines();
    appendToConsole(t("ms.stopped", { n: k }));
  });
}
