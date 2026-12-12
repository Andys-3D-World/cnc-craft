/**
 * JOB: G-Code laden, starten, pausieren, stoppen
 *
 * Mit Maschine:  der Rust-Teil sendet den Job (Puffer-Zählung, Werkzeugwechsel, Fehler-Pause),
 *                hier werden nur seine Fortschritts-Ereignisse angezeigt (siehe machine.ts).
 * Ohne Maschine: Demo-Ablauf – die Zeilen werden nur "abgehakt" (für Simulation und Tests).
 *
 * Ereignisse für andere Teile:
 *   "cnc-job-loaded"   – neuer Job (Simulation zeigt ihn an)
 *   "cnc-job-progress" – Fortschritt (Simulation läuft live mit)
 *   "cnc-job-done"     – Job fertig/abgebrochen (Material-Platte wird markiert)
 *
 * Laden, Fortschritt, Live-Bearbeitung, Start und Demo laufen in Rust (src-ui/jobrun.rs). Hier bleiben der Zustand
 * (streamState), Pause und Stopp – die warten nie auf Rust.
 */
import { latheStartOk } from "./lathe/latheStart";
import { probeRunning } from "./probe";
import { aAxisRefused } from "./rotary";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { readTextFile } from "@tauri-apps/plugin-fs";
import { t } from "./i18n/i18n";
import { machine, MACHINE_EVENT, jobStart, jobPause, jobResume, jobStop, jobPatch } from "./machine";
import { isLathe, getMachineMode } from "./machineMode";
import { stockBed } from "./stock";
import { getHeightMap, heightMapEnabled, heightRange } from "./heightMap";
import { stopCount } from "./stopSignal";
import { compensateInRust } from "./heightMapRust";
import { marksNow, resumeInRust } from "./jobResumeRust";
import { ResumeMark } from "./jobResume";
import { ensureWcsForJob } from "./wcsSync";
import { macroRunning } from "./macroRun";
import { toolChangeBusy, tcAbort } from "./toolChange";
import { limitsAllowStart } from "./ui/limitGuard";
import { magazineAllowsStart } from "./ui/magazineStart";
import { checkFileLines } from "./fileCheck";
import { jobLines } from "./jobLines";
import { lintKindOf, type LintIssue } from "./gcodeLint";
import { laserSettings } from "./laserLayers";
import { rustUiNow } from "./rustUi";

// Zustand des aktuellen Jobs
export const streamState = {
  isRunning: false,
  isPaused: false,
  shouldStop: false,
  currentLine: 0,
  totalLines: 0,
  loadedLines: [] as string[],
  label: "",                // Name des Jobs (Dateiname oder "aktuelle Zeichnung")
  bed: 0,                   // Bett, dessen Material-Platte der Job verbraucht
  onMachine: false,         // läuft gerade an der echten Maschine?
  sentOrigin: null as number[] | null, // je gesendeter Zeile die Original-Zeile (Höhenkarte, Fortsetzen; sonst 1:1)
  compensated: false,       // mit Höhenkarte gesendet? (dann keine Live-Bearbeitung: neue Zeilen wären nicht angepasst)
  firstTool: "",              // Kennung des ersten Werkzeugs (nur Jobs aus der Zeichnung, für das Werkzeugmagazin)
  fromFile: false,            // aus einer Datei (auch danach bearbeitet): fremder G-Code
  fileIssues: [] as LintIssue[], // was an der Datei auffällt (fileCheck.ts) – nur Hinweis, gestartet wird weiter von Hand
  marks: [] as ResumeMark[],  // Formen/Ebenen im Job (zum Fortsetzen)
  card: false as false | "ours" | "found", // Job läuft von der SD-Karte des Boards ("found" = nicht von hier gestartet)
  abortLine: -1               // nach einem Abbruch: so viele Zeilen hatte die Maschine bestätigt (-1 = kein Abbruch)
};

let logFn: (s: string) => void = () => {};

// Mehrere Maschinen: Job-Zustand je Maschine (die ausgewählte steht in streamState)
const parked = new Map<string, typeof streamState>();

/** Rust-Teil (beim ersten Gebrauch angemeldet) */
let host: any = null;
function rs(): any | null {
  const ui = rustUiNow();
  if (!ui?.jr_init) return null;
  if (!host) {
    host = {
      t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => logFn(s), streamState, machine, parked,
      get laserSettings() { return laserSettings; },
      getMachineMode, isLathe, jobLines, marksNow, stockBed, lintKindOf, checkFileLines, openDialog: open, readTextFile, invoke,
      probeRunning, stopCount, latheStartOk, ensureWcsForJob, resumeInRust, macroRunning, aAxisRefused,
      getHeightMap, heightMapEnabled, compensateInRust, heightRange, magazineAllowsStart, limitsAllowStart, jobStart, jobPatch,
    };
    ui.jr_init(host);
  }
  return ui;
}

/** Öffnet eine G-Code-Datei und legt sie im Stream-Speicher bereit. */
export async function loadGcodeFromFile(appendToConsole: (t: string) => void): Promise<boolean> {
  return !!(await rs()?.jr_load_file(appendToConsole));
}

/** G-Code-Text als Job bereitlegen (aus Datei oder direkt aus der Zeichnung / Simulation). */
export function loadGcodeFromText(content: string, label: string, appendToConsole: (t: string) => void, fromFile = false): boolean {
  return !!rs()?.jr_load_text(content, label, appendToConsole, fromFile);
}

// ---------------- Live-Bearbeitung eines laufenden Jobs ----------------

/**
 * Erste Original-Zeile, die im laufenden Job noch geändert werden darf.
 * 0 = kein Job läuft (alles frei), null = Live-Bearbeitung hier nicht möglich (Höhenkarte, kein GRBL).
 */
export function liveEditFloor(): number | null {
  const r = rs();
  return r ? r.jr_floor() : null;
}

/**
 * Laufenden Job auf neue Zeilen umstellen. Geändert werden darf nur ab liveEditFloor()
 * (der Rust-Teil prüft das noch einmal, während er sendet). Gibt "" oder einen Fehler-Schlüssel zurück.
 */
export async function patchRunningJob(edited: string[]): Promise<string> {
  const r = rs();
  return r ? await r.jr_patch(edited) : "unsupported";
}

function emitProgress() { rs()?.jr_progress(); }

/** Ereignisse der echten Maschine an den Job-Zustand anbinden (einmal beim Start) */
export function initStreamEvents(appendToConsole: (t: string) => void) {
  logFn = appendToConsole;
  window.addEventListener(MACHINE_EVENT, (e: Event) => {
    const { type, data } = (e as CustomEvent).detail || {};
    rs()?.jr_event(String(type), data);
  });
}

/**
 * Startet den Job: an der Maschine (wenn verbunden) oder als Demo.
 */
export async function startStreaming(_isConnected: () => boolean, appendToConsole: (t: string) => void, resumeFrom = -1) {
  logFn = appendToConsole;
  await rs()?.jr_start(appendToConsole, resumeFrom);
}

/** SD-Karte des Boards: Job schreiben (startet nichts) oder den geschriebenen starten (Rust: jr_card) */
export async function cardJob(appendToConsole: (t: string) => void, run: boolean) {
  logFn = appendToConsole;
  await rs()?.jr_card(appendToConsole, run);
}

/** Check the program in the controller's check mode ($C, GRBL family only – Rust: jr_check, checkmode.rs) */
export async function checkJob(appendToConsole: (t: string) => void) {
  logFn = appendToConsole;
  await rs()?.jr_check(appendToConsole);
}

export async function pauseStreaming(appendToConsole: (t: string) => void) {
  if (!streamState.isRunning) return;
  if (streamState.onMachine) {
    // Werkzeugwechsel läuft: weiter geht es nur über dessen Fenster (nach dem Messen und deiner Bestätigung)
    if (toolChangeBusy()) { appendToConsole(t("tc.useDialog")); return; }
    try {
      if (machine.job.paused) { await jobResume(); appendToConsole(t("stream.resumed")); }
      else { await jobPause(); appendToConsole(t("stream.paused")); }
    } catch (e) { appendToConsole(`${t("log.error")} ${e}`); }
    return;
  }
  streamState.isPaused = !streamState.isPaused;
  appendToConsole(streamState.isPaused ? t("stream.paused") : t("stream.resumed"));
  emitProgress();
}

export async function stopStreaming() {
  if (!streamState.isRunning) return;
  if (streamState.onMachine) {
    // läuft gerade ein Werkzeugwechsel: Antast-Fahrt sofort beenden, nichts mehr schicken
    tcAbort(t("tc.why.user"), false);
    try { await jobStop(); logFn(t("m.stopping")); } catch (e) { logFn(`${t("log.error")} ${e}`); }
    return;
  }
  streamState.shouldStop = true;
  streamState.isPaused = false;
}
