/**
 * GAMEPAD – Maschine mit Xbox-/PlayStation-/Noname-Controller fahren und bedienen
 *
 * Liest das Gamepad über Rust (gamepad.rs) – das Fenster meldet Controller auf dem Mac oft nicht – und nur ersatzweise
 * über die Gamepad-Schnittstelle des Fensters. Schickt kurze Jog-Schritte ($J=…), solange der Totmann-Knopf gehalten
 * und ein Stick ausgelenkt ist. Die Regeln und Rechnungen stehen in gamepadLogic.ts.
 * Lesen, Knöpfe, Sticks und Fahrt laufen in Rust (src-ui/gpad.rs, gpad_tick). Hier bleibt, was anhält (stopDrive,
 * Stopp-Knopf, Fokus weg, Maschinenwechsel) und die Einstellungen; wirft der Rust-Takt, hält das Fenster die Fahrt an.
 *
 * Sicherheit – die Maschine stoppt sofort (0x85), wenn:
 *   Totmann los · Stick in der Mitte · Fenster verliert den Fokus · Gamepad weg · Job/Alarm/Fenster/Antasten ·
 *   Maschine wird gewechselt · ein Schritt kommt mit Fehler zurück
 * Geht auch das nicht mehr (Kabel ab), hält sie nach den wenigen Schritten in der Warteschlange von selbst an.
 * 0x85 wird nur geschickt, wenn das Gamepad selbst gefahren ist – sonst würde es z. B. eine Antast-Fahrt abbrechen.
 *
 * Rust liest auch ohne Fokus: Stopp und Pause gehen dann weiter, alles andere sperrt die Fokus-Regel.
 */
import { isLathe } from "./machineMode";
import { jogNow, jogSure, velOk, capOk, holdStepOk, cfgOk } from "./jogRulesRust";
import { invoke } from "@tauri-apps/api/core";
import { t } from "./i18n/i18n";
import { zeroCommand } from "./wcs";
import { macroRunning } from "./macroRun";
import { machine, MACHINE_EVENT, RT, send, sendAndWait, realtime, activeMachineId, addBeforeSwitch } from "./machine";
import { streamState, startStreaming, pauseStreaming } from "./machineStream";
import { bedSizeMm } from "./editor/editorState";
import { toolChangeBusy, tcAbort } from "./toolChange";
import { probeRunning, abortProbe } from "./probe";
import { askChoice } from "./ui/unsavedDialog";
import { holdJogStop, travelEnv } from "./holdJog";
import { travelBox, planHoldStep } from "./holdJogLogic";
import { jogBed } from "./jogLimit";
import { rustUiNow } from "./rustUi";
import {
  GamepadConfig, BlockReason, ACTIONS, SPEED_LEVELS, DEFAULT_LEVEL, TICK_MS, STEP_S, MAX_INFLIGHT,
  normalizeConfig, stickValue, updateArmed, velocity, limitToMachine, lookahead, blockReason, isDriving, canStartDrive, resolveAction,
} from "./gamepadLogic";

const KEY = "cnc_craft_gamepad";

/** Zustand eines Gamepads, egal aus welcher Quelle */
interface PadState { key: string; id: string; standard: boolean; buttons: boolean[]; axes: number[] }

/** Was die Anzeige wissen muss */
export interface GamepadView {
  api: boolean;                // kennt das Fenster die Gamepad-Schnittstelle?
  pad: PadState | null;
  reason: BlockReason | null;  // warum gerade nichts fahren darf
  deadman: boolean;
  driving: boolean;
  level: number;
}

let log: (s: string) => void = () => {};
let cfg: GamepadConfig = normalizeConfig(null);
let listener: ((v: GamepadView) => void) | null = null;
let wanted: () => boolean = () => false;   // Anzeige offen? Dann auch bei „aus“ lesen

/** Zustand (Rust liest und schreibt mit) */
const gs = {
  level: DEFAULT_LEVEL,
  prevButtons: null as boolean[] | null,  // für „gerade gedrückt“; null = noch kein Stand bekannt
  armed: [false, false, false],
  confirming: false,
  lastPadKey: "",
  // laufende Fahrt
  driving: false,
  generation: 0,     // Antworten auf Schritte einer beendeten Fahrt zählen nicht mehr
  jogEnd: [0, 0, 0] as number[],
  queuedUntil: 0,    // bis wann die geschickten Schritte reichen
  inflight: 0,
  edgeSeen: new Set<string>(),
  cancelAt: -Infinity,
  cancelRetries: 0,
  lastRetry: 0,
  // Antwort der Rust-Abfrage (gamepad_read)
  rustPad: null as PadState | null,
  rustAt: -Infinity,
  rustBusy: false,
};

export function gamepadConfig(): GamepadConfig { return cfg; }

export function setGamepadConfig(next: GamepadConfig) {
  cfg = jogNow(["normalizeConfig", next], () => normalizeConfig(next), cfgOk); // Rust prüft die Werte, sonst das Fenster
  try { localStorage.setItem(KEY, JSON.stringify(cfg)); } catch { /* egal */ }
  if (!cfg.enabled) stopDrive();
}

/** Anzeige anmelden. isOpen: soll auch bei ausgeschaltetem Gamepad gelesen werden (für die Live-Anzeige)? */
export function setGamepadListener(fn: (v: GamepadView) => void, isOpen: () => boolean) { listener = fn; wanted = isOpen; }

const IN_TAURI = "__TAURI_INTERNALS__" in window;

/** Fahrt sofort beenden. Tut nichts, wenn das Gamepad gerade nicht fährt. */
function stopDrive() {
  if (!gs.driving) return;
  gs.driving = false;
  gs.generation++;
  gs.inflight = 0;
  gs.cancelAt = performance.now();
  gs.cancelRetries = 0;
  sendCancel();
}

function sendCancel() {
  gs.lastRetry = performance.now();
  realtime(RT.jogCancel).catch(() => undefined); // Verbindung weg: die Warteschlange läuft von selbst leer
}

/** Stopp-Knopf: was gerade fährt, hält an – egal woher die Fahrt kommt */
function stopNow() {
  stopDrive();
  holdJogStop(); // auch ein gedrückt gehaltener Pfeil auf dem Bildschirm
  gs.armed = [false, false, false];
  const guard = (p: Promise<unknown>) => p.catch(e => log(`${t("log.error")} ${e}`));
  if (toolChangeBusy()) { tcAbort(t("tc.why.user"), false); return; }
  if (probeRunning()) { abortProbe(true); return; }
  if (machine.job.active || streamState.isRunning) {
    if (!(machine.job.active ? machine.job.paused : streamState.isPaused)) void pauseStreaming(log);
    return;
  }
  if (machine.status.state === "Jog") guard(realtime(RT.jogCancel));
  else if (machine.status.state === "Run") guard(realtime(RT.hold));
}

/** Job-Start nur nach Bestätigung auf dem Bildschirm (mit Maus oder Tastatur, nicht mit dem Gamepad) */
async function confirmStart() {
  if (gs.confirming) return;
  gs.confirming = true;
  const id = activeMachineId();
  let answer: "start" | "cancel" = "cancel";
  try {
    answer = await askChoice(t("gp.startTitle"), t("gp.startText", { n: streamState.loadedLines.length }), [
      { key: "cancel", label: t("dlg.cancel"), cancel: true },
      { key: "start", label: t("rp.start"), primary: true },
    ]);
  } finally { gs.confirming = false; }
  if (answer !== "start") return;
  // Während das Fenster offen war, kann sich alles geändert haben
  if (id !== activeMachineId() || resolveAction("startPause", rs()?.gpad_context(), true) !== "start") { log(t("gp.startGone")); return; }
  void startStreaming(() => machine.connected, log);
}

/** Rust-Teil (beim ersten Gebrauch angemeldet) */
let host: any = null;
function rs(): any | null {
  const ui = rustUiNow();
  if (!ui?.gpad_init) return null;
  if (!host) {
    host = {
      t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (m: string) => log(m), gs, machine, streamState, IN_TAURI,
      cfg: () => cfg, wanted: () => wanted(), listener: () => listener,
      readRust: () => invoke<PadState | null>("gamepad_read"),
      toolChangeBusy, probeRunning, macroRunning, stopDrive, sendCancel, stopNow, confirmStart: () => void confirmStart(),
      pause: () => void pauseStreaming(log), realtime, RT, send, zeroCommand, isLathe,
      blockReason, isDriving, canStartDrive, resolveAction, stickValue, updateArmed, lookahead, ACTIONS, SPEED_LEVELS,
      jogBed, bedSizeMm, travelEnv, sendAndWait, STEP_S, MAX_INFLIGHT,
      // Rust plant sofort (WebAssembly); jede Antwort wird geprüft, sonst plant das Fenster (jogRulesRust.ts)
      vel: (stick: number[], level: number) => {
        const fc = { maxFeed: cfg.maxFeed, maxFeedZ: cfg.maxFeedZ };
        return jogNow(["velocity", stick, fc, level], () => velocity(stick, cfg, level), r => velOk(r, stick, fc));
      },
      cap: (vel: number[], caps: (number | undefined)[]) => jogNow(["limitToMachine", vel, caps], () => limitToMachine(vel, caps), r => capOk(r, vel, caps)),
      box: (env: ReturnType<typeof travelEnv>) => jogSure(["travelBox", env], () => travelBox(env)),
      step: (v: number[], from: number[], bed: { w: number; h: number }, box: ([number, number] | null)[]) =>
        jogNow(["planHoldStep", v, from, bed, box], () => planHoldStep(v, from, bed, box), r => holdStepOk(r, v, from, bed, box)),
    };
    ui.gpad_init(host);
  }
  return ui;
}

/** Ein Takt in Rust; wirft er (oder fehlt Rust), hält das Fenster eine laufende Fahrt sofort an */
function tick() {
  try { if (rs()) { rs().gpad_tick(); return; } } catch (e) { log(`${t("log.error")} ${e}`); }
  stopDrive();
}

export function initGamepad(logFn: (s: string) => void) {
  log = logFn;
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) || "null");
    cfg = jogNow(["normalizeConfig", raw], () => normalizeConfig(raw), cfgOk);
  } catch { cfg = normalizeConfig(null); }

  const stopAndDisarm = () => { stopDrive(); gs.armed = [false, false, false]; gs.prevButtons = null; };
  window.addEventListener("blur", stopAndDisarm);
  document.addEventListener("visibilitychange", () => { if (document.hidden) stopAndDisarm(); });
  window.addEventListener("pagehide", stopAndDisarm);
  window.addEventListener("gamepaddisconnected", stopAndDisarm);
  window.addEventListener(MACHINE_EVENT, e => {
    const type = (e as CustomEvent).detail?.type;
    if (type === "disconnected" || type === "alarm" || type === "job-error") stopAndDisarm();
    else if (type === "job-progress" && machine.job.active) stopDrive();
  });
  // Abbruch muss noch an die bisherige Maschine gehen
  addBeforeSwitch(async () => {
    const was = gs.driving;
    gs.driving = false;
    gs.generation++;
    gs.inflight = 0;
    gs.armed = [false, false, false];
    if (was) { gs.cancelAt = performance.now(); gs.cancelRetries = 5; await realtime(RT.jogCancel).catch(() => undefined); }
  });
  window.setInterval(tick, TICK_MS);
}
