/**
 * GEDRÜCKT HALTEN ZUM FAHREN – anhalten (Regeln und Rechnungen: holdJogLogic.ts)
 *
 * Die Pfeil-Knöpfe (connection.ts) melden nur „gedrückt“ und „losgelassen“. Das Fahren selbst (Drücken prüfen, im Takt
 * die kurzen `$J=`-Schritte nachschieben, Sperren erkennen) ist in Rust (src-ui/hjog.rs). Hier bleibt alles, was
 * anhält – Loslassen, Jog-Abbruch (0x85), Stopp-Knöpfe, Maschinenwechsel: das wartet nie auf Rust.
 *
 * Die Maschine hält sofort an, wenn:
 *   Knopf los · Maus verlässt den Knopf · Fenster verliert den Fokus oder wird versteckt · Verbindung weg · Alarm ·
 *   Job startet · Stopp-Knopf (oben, ■ in der Mitte, Gamepad) · Maschine wird gewechselt · ein Fenster geht auf ·
 *   Antasten/Werkzeugwechsel/Makro beginnt · ein Schritt kommt mit Fehler oder gar nicht zurück.
 * Danach muss der Knopf neu gedrückt werden – eine unterbrochene Fahrt geht nie von selbst weiter.
 * Geht auch 0x85 nicht mehr hinaus (Kabel ab), bleibt die Maschine nach den wenigen Schritten in der Warteschlange stehen.
 * 0x85 geht nur an die GRBL-Familie und nur, wenn diese Fahrt selbst gefahren ist.
 */
import { t } from "./i18n/i18n";
import { machine, MACHINE_EVENT, RT, sendAndWait, realtime, addBeforeSwitch } from "./machine";
import { streamState } from "./machineStream";
import { bedSizeMm } from "./editor/editorState";
import { jogBed } from "./jogLimit";
import { toolChangeBusy } from "./toolChange";
import { probeRunning } from "./probe";
import { macroRunning } from "./macroRun";
import { jogNow, jogSure, holdVelOk, aheadOk, holdStepOk } from "./jogRulesRust";
import {
  TICK_MS, STEP_S, MAX_INFLIGHT, HoldBlock, holdBlock, holdAction, holdSupported, shouldRetryCancel,
  holdVelocity, aheadMs, travelBox, planHoldStep,
} from "./holdJogLogic";
import { rustUiNow } from "./rustUi";

interface Held { dir: number[]; feed: () => number; onEnd: () => void }

let log: (s: string) => void = () => {};

/** Zustand der Fahrt (Rust liest und schreibt mit) */
const hs = {
  held: null as Held | null,
  driving: false,
  generation: 0,     // Antworten auf Schritte einer beendeten Fahrt zählen nicht mehr
  jogEnd: [0, 0, 0], // Ziel des zuletzt geschickten Schritts
  queuedUntil: 0,    // bis wann die geschickten Schritte reichen
  inflight: 0,
  edgeSeen: new Set<string>(),
  cancelAt: -Infinity,
  cancelRetries: 5,
  lastSent: 0,
  timer: null as number | null,
};

/** Wie bei der Startprüfung (ui/limitGuard.ts): $22 an und seit dem Verbinden kein Alarm */
export function travelEnv() {
  const num = (k: string) => parseFloat(machine.settings.get(k) ?? "");
  const { mpos, wpos } = machine.status;
  return {
    travel: [num("$130"), num("$131"), num("$132")],
    homeDirMask: num("$23") | 0,
    pulloff: num("$27"),
    homed: ((num("$22") | 0) & 1) === 1 && machine.homeState !== "lost",
    mpos, wpos,
  };
}

function sendCancel() {
  hs.lastSent = performance.now();
  // nie GRBL-Bytes an Marlin, Ruida oder K40
  if (!machine.connected || !holdSupported(machine.protocol, machine.firmware)) return;
  realtime(RT.jogCancel).catch(() => undefined); // Verbindung weg: die Warteschlange läuft von selbst leer
}

/** Fahrt sofort beenden (0x85). Tut nichts, wenn gerade nicht gefahren wird. */
function stopDrive() {
  if (!hs.driving) return;
  hs.driving = false;
  hs.generation++;
  // Nur ein Schritt, der beim Abbruch noch unterwegs war, kann danach ankommen – dann den Abbruch wiederholen
  hs.cancelRetries = hs.inflight > 0 ? 0 : 5;
  hs.inflight = 0;
  hs.cancelAt = performance.now();
  sendCancel();
}

/** Gedrückt-Halten beenden: anhalten und den Knopf wieder freigeben. why = Meldung, warum (nicht beim normalen Loslassen) */
function endHold(why?: HoldBlock | "failed") {
  const h = hs.held;
  hs.held = null;
  stopDrive();
  if (h) h.onEnd();
  if (why === "failed") log(t("hj.failed"));
  else if (why) log(t("hj.stopped", { why: t("hj.why." + why) }));
}

function stopTimer() { if (hs.timer !== null) { clearInterval(hs.timer); hs.timer = null; } }
function ensureTimer() {
  // wirft der Rust-Takt, hält das Fenster die Fahrt selbst an
  if (hs.timer === null) hs.timer = window.setInterval(() => { try { rs()?.hj_tick(); } catch { endHold(); } }, TICK_MS);
}

/** Rust-Teil (beim ersten Gebrauch angemeldet) */
let host: any = null;
function rs(): any | null {
  const ui = rustUiNow();
  if (!ui?.hj_init) return null;
  if (!host) {
    host = {
      t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (m: string) => log(m), hs, machine, streamState,
      toolChangeBusy, probeRunning, macroRunning, holdBlock, holdAction, shouldRetryCancel, endHold, sendCancel, ensureTimer, stopTimer,
      jogBed, bedSizeMm, travelEnv, sendAndWait, STEP_S, MAX_INFLIGHT,
      // Rust plant sofort (WebAssembly); jede Antwort wird geprüft, sonst plant das Fenster (jogRulesRust.ts)
      vel: (dir: number[], feed: number, caps: (number | undefined)[]) =>
        jogNow(["holdVelocity", dir, feed, caps], () => holdVelocity(dir, feed, caps), r => holdVelOk(r, dir, feed, caps)),
      ahead: (v: number[], accels: (number | undefined)[]) => jogNow(["aheadMs", v, accels], () => aheadMs(v, accels), aheadOk),
      box: (env: ReturnType<typeof travelEnv>) => jogSure(["travelBox", env], () => travelBox(env)),
      step: (v: number[], from: number[], bed: { w: number; h: number }, box: ([number, number] | null)[]) =>
        jogNow(["planHoldStep", v, from, bed, box], () => planHoldStep(v, from, bed, box), r => holdStepOk(r, v, from, bed, box)),
    };
    ui.hj_init(host);
  }
  return ui;
}

/**
 * Knopf gedrückt. Rückgabe: true = die Fahrt läuft an (onEnd kommt, wenn sie endet – auch ohne Loslassen).
 * false = geht gerade nicht, die Meldung steht schon in der Konsole. Ohne Rust-Oberfläche fährt nichts.
 */
export function holdPress(dir: number[], feed: () => number, onEnd: () => void): boolean {
  return rs()?.hj_press(dir, feed, onEnd) ?? false;
}

/** Knopf losgelassen (oder Maus raus, Fokus weg …): sofort anhalten */
export function holdRelease() {
  if (!hs.held && !hs.driving) return;
  endHold();
  ensureTimer(); // für die Wiederholung des Abbruchs
}

/** Stopp-Knöpfe: läuft gerade ein Halte-Fahren, sofort beenden. true = es lief eines. */
export function holdJogStop(): boolean {
  const was = !!hs.held || hs.driving;
  if (was) holdRelease();
  return was;
}

export function holdJogActive(): boolean { return !!hs.held; }

export function initHoldJog(logFn: (s: string) => void) {
  log = logFn;
  window.addEventListener("blur", () => holdRelease());
  // Maustaste irgendwo losgelassen (auch wenn der Knopf es nicht mitbekommt)
  window.addEventListener("pointerup", () => holdRelease(), true);
  window.addEventListener("pointercancel", () => holdRelease(), true);
  document.addEventListener("visibilitychange", () => { if (document.hidden) holdRelease(); });
  window.addEventListener("pagehide", () => holdRelease());
  window.addEventListener(MACHINE_EVENT, e => {
    const type = (e as CustomEvent).detail?.type;
    if (!hs.held && !hs.driving) return;
    if (type === "disconnected") endHold("notConnected");
    else if (type === "alarm") endHold("alarm");
    else if (type === "job-error" || (type === "job-progress" && machine.job.active)) endHold("job");
  });
  // Abbruch muss noch an die bisherige Maschine gehen
  addBeforeSwitch(async () => {
    const h = hs.held;
    hs.held = null;
    const was = hs.driving;
    hs.driving = false;
    hs.generation++;
    hs.inflight = 0;
    hs.cancelRetries = 5;
    if (h) h.onEnd();
    if (was && holdSupported(machine.protocol, machine.firmware)) { hs.cancelAt = performance.now(); await realtime(RT.jogCancel).catch(() => undefined); }
  });
}
