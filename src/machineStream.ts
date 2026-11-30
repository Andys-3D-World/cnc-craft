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
 */
import { latheStartOk } from "./lathe/latheStart";
import { probeRunning } from "./probe";
import { aAxisRefused } from "./rotary";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { readTextFile } from "@tauri-apps/plugin-fs";
import { t } from "./i18n/i18n";
import { machine, MACHINE_EVENT, jobStart, jobPause, jobResume, jobStop, jobPatch } from "./machine";
import { isLathe, getMachineMode, MachineMode } from "./machineMode";
import { stockBed } from "./stock";
import { getHeightMap, heightMapEnabled, heightRange } from "./heightMap";
import { importInApp } from "./importers/importRust";
import { checkCompensate, compensateInRust } from "./heightMapRust";
import { checkMarks, resumeInRust } from "./jobResumeRust";
import { resumeMarks, ResumeMark } from "./jobResume";
import { ensureWcsForJob } from "./wcsSync";
import { macroRunning } from "./macroRun";
import { toolChangeBusy, tcAbort } from "./toolChange";
import { limitsAllowStart } from "./ui/limitGuard";
import { magazineAllowsStart } from "./ui/magazineStart";
import { checkFileLines } from "./fileCheck";
import { jobLines } from "./jobLines";
import { lintKindOf, type LintIssue } from "./gcodeLint";
import { laserSettings } from "./laserLayers";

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
  abortLine: -1               // nach einem Abbruch: so viele Zeilen hatte die Maschine bestätigt (-1 = kein Abbruch)
};

/** gesendete Zeilen (Rust zählt diese) -> fertige Original-Zeilen (= Original-Zeile der nächsten offenen gesendeten Zeile) */
function origDone(acked: number, st: typeof streamState = streamState): number {
  const o = st.sentOrigin;
  if (!o) return acked;
  return acked >= o.length ? st.totalLines : o[Math.max(0, acked)];
}

let logFn: (s: string) => void = () => {};

/**
 * Öffnet eine G-Code-Datei und legt sie im Stream-Speicher bereit.
 */
export async function loadGcodeFromFile(appendToConsole: (t: string) => void): Promise<boolean> {
  try {
    const selectedFile = await open({
      multiple: false,
      directory: false,
      title: t("stream.dlgTitle"),
      filters: [{ name: t("stream.dlgFilter"), extensions: ["gcode", "nc", "tap", "txt", "ngc", "gc"] }]
    });
    if (!selectedFile) return false;
    appendToConsole(t("stream.reading"));
    const filePath = typeof selectedFile === "object" && selectedFile !== null ? (selectedFile as any).path : selectedFile;
    const content = await readTextFile(filePath);
    return loadGcodeFromText(content, String(filePath).split(/[\\/]/).pop() || "G-Code", appendToConsole, true);
  } catch (err) {
    appendToConsole(t("stream.loadError", { e: String(err) }));
    return false;
  }
}

/**
 * G-Code-Text als Job bereitlegen (aus Datei oder direkt aus der Zeichnung / Simulation).
 */
export function loadGcodeFromText(content: string, label: string, appendToConsole: (t: string) => void, fromFile = false): boolean {
  if (streamState.isRunning) { appendToConsole(t("stream.alreadyRunning")); return false; }
  streamState.loadedLines = jobLines(content.split(/\r?\n/));
  streamState.totalLines = streamState.loadedLines.length;
  streamState.currentLine = 0;
  streamState.sentOrigin = null;
  streamState.compensated = false;
  const marks = resumeMarks(content);
  checkMarks(content, marks); // Rust liest die Sprungmarken zum Vergleich nach (wartet nicht, sendet nichts)
  streamState.marks = marks.filter(m => m.line < streamState.totalLines);
  streamState.abortLine = -1;
  streamState.label = label;
  streamState.bed = stockBed();
  streamState.firstTool = "";
  streamState.fromFile = fromFile;
  streamState.fileIssues = fromFile ? checkFileLines(streamState.loadedLines, { kind: lintKindOf(getMachineMode()), sMax: laserSettings.sMax }) : [];
  appendToConsole(t("stream.loaded", { n: streamState.totalLines }));
  const first = streamState.fileIssues[0];
  if (first) appendToConsole(t("stream.fileWarn", { n: streamState.fileIssues.length, line: first.line, text: first.text, why: t("fcheck." + first.rule) }));
  updateJobDisplay();
  window.dispatchEvent(new CustomEvent("cnc-job-loaded", { detail: { lines: streamState.loadedLines, label } }));
  return true;
}

// ---------------- Live-Bearbeitung eines laufenden Jobs ----------------

/** Sicherheitsabstand hinter der nächsten zu sendenden Zeile (wie PATCH_MARGIN in machine.rs) */
export const PATCH_MARGIN = 5;

/**
 * Erste Original-Zeile, die im laufenden Job noch geändert werden darf.
 * 0 = kein Job läuft (alles frei), null = Live-Bearbeitung hier nicht möglich (Höhenkarte, kein GRBL).
 */
export function liveEditFloor(): number | null {
  const st = streamState;
  if (!st.isRunning) return 0;
  if (!st.onMachine) return Math.min(st.totalLines, st.currentLine + PATCH_MARGIN); // Demo
  if (st.compensated || machine.protocol !== "grbl" || machine.job.stopping) return null;
  const sentFloor = machine.job.sent + PATCH_MARGIN;
  const o = st.sentOrigin;
  if (!o) return Math.min(st.totalLines, sentFloor);
  // Fortsetzen: Vorspann + Rest 1:1 -> nur der 1:1-Rest am Ende ist änderbar
  const off = o.length - st.totalLines;
  let tail = o.length;
  while (tail > 0 && o[tail - 1] === tail - 1 - off) tail--;
  if (tail === o.length) return null;
  return Math.min(st.totalLines, Math.max(sentFloor, tail) - off);
}

/**
 * Laufenden Job auf neue Zeilen umstellen. Geändert werden darf nur ab liveEditFloor()
 * (der Rust-Teil prüft das noch einmal, während er sendet). Gibt "" oder einen Fehler-Schlüssel zurück.
 */
export async function patchRunningJob(edited: string[]): Promise<string> {
  const st = streamState;
  if (!st.isRunning) return "notRunning";
  const next = jobLines(edited);
  const old = st.loadedLines;
  // eine zusammenhängende Änderung: gleicher Anfang, gleiches Ende
  let a = 0;
  while (a < old.length && a < next.length && old[a] === next[a]) a++;
  let b = 0;
  while (b < old.length - a && b < next.length - a && old[old.length - 1 - b] === next[next.length - 1 - b]) b++;
  const del = old.length - a - b;
  const ins = next.slice(a, next.length - b);
  if (!del && !ins.length) return "";
  const floor = liveEditFloor();
  if (floor === null) return "unsupported";
  if (a < floor) return "locked";
  if (st.onMachine) {
    const o = st.sentOrigin;
    const off = o ? o.length - st.totalLines : 0;
    try {
      await jobPatch(a + off, del, ins, o ? o.length : st.totalLines);
    } catch (e) {
      return String(e);
    }
    if (o) {
      // Rest bleibt 1:1 (gleicher Versatz), nur länger/kürzer
      const n = next.length;
      st.sentOrigin = [...o.slice(0, a + off), ...Array.from({ length: n - a }, (_, i) => a + i)];
    }
  } else if (a < st.currentLine + PATCH_MARGIN) {
    return "locked";
  }
  st.loadedLines = next;
  st.totalLines = next.length;
  const shift = ins.length - del;
  st.marks = st.marks.map(m => m.line >= a + del ? { ...m, line: m.line + shift } : m).filter(m => m.line < st.totalLines);
  updateJobDisplay();
  window.dispatchEvent(new CustomEvent("cnc-job-patched", { detail: { lines: next, from: a, del, ins: ins.length } }));
  return "";
}

function emitProgress() {
  window.dispatchEvent(new CustomEvent("cnc-job-progress", {
    detail: { line: streamState.currentLine, total: streamState.totalLines, running: streamState.isRunning, paused: streamState.isPaused }
  }));
  updateJobDisplay();
}

function emitDone(aborted: boolean, simulated: boolean, s: typeof streamState = streamState, mode: MachineMode = getMachineMode()) {
  s.abortLine = aborted ? s.currentLine : -1;
  window.dispatchEvent(new CustomEvent("cnc-job-done", {
    detail: {
      aborted, line: s.currentLine, lines: s.loadedLines, from: s.sentOrigin?.[0] ?? 0, // Fortsetzen: erste gesendete Zeile
      label: s.label, simulated, mode, bed: s.bed
    }
  }));
}

// Mehrere Maschinen: Job-Zustand je Maschine (die ausgewählte steht in streamState)
const parked = new Map<string, typeof streamState>();

/** Ereignisse der echten Maschine an den Job-Zustand anbinden (einmal beim Start) */
export function initStreamEvents(appendToConsole: (t: string) => void) {
  logFn = appendToConsole;
  window.addEventListener(MACHINE_EVENT, (e: Event) => {
    const { type, data } = (e as CustomEvent).detail || {};
    if (type === "switched") {
      // Job-Zustand der alten Maschine wegpacken, den der neuen holen
      if (data.from) parked.set(data.from, { ...streamState });
      const next = parked.get(data.id);
      parked.delete(data.id);
      if (next) Object.assign(streamState, next);
      else Object.assign(streamState, { isRunning: false, isPaused: false, shouldStop: false, currentLine: 0, onMachine: false });
      if (streamState.onMachine && machine.job.active) streamState.currentLine = origDone(machine.job.acked);
      if (streamState.onMachine && !machine.job.active) { streamState.isRunning = false; streamState.onMachine = false; }
      emitProgress();
      return;
    }
    if (type === "bg-job-done") {
      // Job einer Maschine im Hintergrund ist fertig: Platte für DEREN Maschinenart markieren
      const s = parked.get(data.conn);
      if (!s || !s.onMachine) return;
      s.currentLine = data.data?.aborted ? origDone(data.data.acked ?? 0, s) : s.totalLines;
      s.isRunning = false; s.isPaused = false; s.onMachine = false;
      emitDone(!!data.data?.aborted, false, s, data.mode || getMachineMode());
      if (data.gone) parked.delete(data.conn);
      return;
    }
    if (!streamState.onMachine) return;
    if (type === "job-progress") {
      streamState.currentLine = origDone(data.acked);
      streamState.isPaused = !!data.paused;
      emitProgress();
    } else if (type === "job-done") {
      streamState.currentLine = data.aborted ? origDone(data.acked) : streamState.totalLines;
      streamState.isRunning = false;
      streamState.isPaused = false;
      streamState.onMachine = false;
      emitProgress();
      emitDone(!!data.aborted, false);
    } else if (type === "disconnected") {
      streamState.isRunning = false;
      streamState.isPaused = false;
      streamState.onMachine = false;
      emitProgress();
      emitDone(true, false);
    }
  });
}

/**
 * Startet den Job: an der Maschine (wenn verbunden) oder als Demo.
 */
/**
 * Stopp zwischen dem Klick auf Start und dem eigentlichen Start (Bohrzyklen umwandeln, Koordinatensystem lesen,
 * Höhenkarte, Fragen zu Magazin und Grenzen): der Startvorgang wird abgebrochen, der Job startet dann nicht mehr.
 */
let startEpoch = 0;
export function cancelPendingStart() { startEpoch++; }

export async function startStreaming(_isConnected: () => boolean, appendToConsole: (t: string) => void, resumeFrom = -1) {
  logFn = appendToConsole;
  const epoch = startEpoch;
  if (streamState.isRunning) { appendToConsole(t("stream.alreadyRunning")); return; }
  if (probeRunning()) { appendToConsole(t("pr.running")); return; }
  if (streamState.loadedLines.length === 0) { appendToConsole(t("stream.noGcode")); return; }

  // Fertiger Job wird von vorne gestartet
  if (streamState.currentLine >= streamState.totalLines) streamState.currentLine = 0;

  // Bohrzyklen (G81/G83/G84 …): kennt GRBL nicht -> vorher in G0/G1 umwandeln (cycles.rs).
  // Jede neue Zeile merkt sich ihre Original-Zeile, Fortschritt/Fortsetzen zeigen weiter auf die Datei
  let src = streamState.loadedLines;
  let srcOrigin: number[] | null = null;
  if (machine.connected) {
    try {
      const e = await invoke<{ lines: string[]; origin: number[]; holes: number; taps: number; changed: boolean }>("gcode_expand_cycles", { lines: src });
      if (e.changed) {
        src = e.lines;
        srcOrigin = e.origin;
        if (e.holes) appendToConsole(t("cyc.expanded", { n: e.holes, lines: e.lines.length }));
        if (e.taps) appendToConsole(t("cyc.tapWarn", { n: e.taps }));
      }
    } catch (e) {
      // "Zeilenindex:Grund"
      const m = String(e).match(/^(\d+):(.*)$/);
      if (!m) { appendToConsole(t("cyc.refused", { n: "?", line: "", why: String(e) })); return; }
      const idx = Number(m[1]);
      const why = m[2].startsWith("unsupported") ? t("cyc.err.unsupported", { code: m[2].slice(12) }) : t("cyc.err." + m[2]);
      appendToConsole(t("cyc.refused", { n: idx + 1, line: streamState.loadedLines[idx] || "", why }));
      return;
    }
  }

  // Drehbank: kein Fortsetzen mitten im Programm, und vor jedem Start die Sicherheitsfrage
  if (isLathe()) {
    if (resumeFrom > 0) { appendToConsole(t("lathe.noResume")); return; }
    if (machine.connected && (!await latheStartOk() || streamState.isRunning || !machine.connected || !isLathe())) return;
  }

  // Koordinatensystem frisch lesen (Fortsetzen braucht es; M30/Reset können es umgestellt haben)
  if (machine.connected && machine.status.state !== "Alarm" && !await ensureWcsForJob()) return;

  // Fortsetzen: Vorspann (Zustand herstellen) + Job ab der Zeile; jede Zeile merkt sich ihre Original-Nummer
  let base = src;
  let baseOrigin: number[] | null = srcOrigin;
  if (resumeFrom > 0) {
    try {
      // umgewandelte Bohrzyklen: ab der ersten neuen Zeile, die zur gewählten Original-Zeile gehört
      const from = srcOrigin ? Math.max(0, srcOrigin.findIndex(o => o >= resumeFrom)) : resumeFrom;
      // in der App baut Rust den Vorspann (jobresume.rs), sonst das Fenster
      const plan = await resumeInRust(src, from, getMachineMode(), machine.protocol === "grbl" ? machine.wcs : "");
      base = [...plan.pre, ...plan.rest];
      baseOrigin = [...plan.pre.map(() => from), ...plan.rest.map((_, i) => from + i)];
      if (srcOrigin) baseOrigin = baseOrigin.map(i => srcOrigin![i]);
      appendToConsole(t("res.started", { n: resumeFrom + 1, pre: plan.pre.length }));
    } catch (e) {
      appendToConsole(t("res.refused", { e: (e as Error).message || String(e) }));
      return;
    }
  }

  if (machine.connected) {
    if (machine.status.state === "Alarm") { appendToConsole(t("m.unlockFirst")); return; }
    if (macroRunning()) { appendToConsole(t("macro.block.busy")); return; }
    // Laser-Modus an der Fräse: GRBL schaltet die Spindel bei jeder Eilfahrt (G0) ab und bei G1 ohne Hochlaufzeit
    // wieder an – der Fräser fährt dann stehend oder halb drehend ins Material
    if ((getMachineMode() === "mill" || isLathe()) && machine.protocol === "grbl" && machine.settings.get("$32") === "1"
      && streamState.loadedLines.some(l => /\bM0?[34]\b/i.test(l))) { appendToConsole(t("stream.laserModeMill")); return; }
    const refused = aAxisRefused(streamState.loadedLines);
    if (refused) { appendToConsole(refused); return; }
    // Höhenkarte: Z an die gemessene Oberfläche anpassen (nur Fräse mit GRBL)
    let send = base;
    streamState.sentOrigin = baseOrigin;
    streamState.compensated = false;
    const hm = getHeightMap();
    if (heightMapEnabled() && hm && getMachineMode() === "mill" && machine.protocol === "grbl") {
      try {
        // in der App rechnet Rust (heightmap.rs), sonst das Fenster; gesendet wird erst nach den Prüfungen unten
        const c = await compensateInRust(base, hm);
        if (c.via === "window") checkCompensate(base, hm, c, () => streamState.isRunning); // Rust rechnet erst nach dem Job nach
        send = c.lines;
        streamState.compensated = true;
        streamState.sentOrigin = baseOrigin ? c.origin.map(i => baseOrigin![i]) : c.origin;
        const r = heightRange(hm);
        appendToConsole(t("hm.applied", { min: r.min.toFixed(2), max: r.max.toFixed(2), n: c.lines.length }));
        if (c.outside) appendToConsole(t("hm.outside", { n: c.outside }));
      } catch (e) {
        const k = (e as { key?: unknown })?.key, line = (e as { line?: unknown })?.line;
        if (typeof k === "string" && typeof line === "number" && !importInApp()) checkCompensate(base, hm, { error: k, line }, () => streamState.isRunning);
        appendToConsole(t("hm.refused", { e: (e as Error).message || String(e) }));
        return;
      }
    }
    // Maschinengrenzen: geprüft wird genau das, was gleich gesendet wird
    // Werkzeugmagazin: Plätze und Werkzeug in der Spindel (fährt höchstens nach einer Frage und startet nie den Job)
    if (!await magazineAllowsStart(send, streamState.firstTool, resumeFrom > 0, appendToConsole)) return;
    if (!await limitsAllowStart(send, appendToConsole)) return;
    if (streamState.isRunning || !machine.connected || machine.status.state === "Alarm") return; // während der Frage geändert
    if (epoch !== startEpoch) return; // inzwischen Stopp gedrückt: nicht mehr starten
    try {
      streamState.currentLine = Math.max(0, resumeFrom);
      streamState.isRunning = true;
      streamState.isPaused = false;
      streamState.onMachine = true;
      const n = await jobStart(send);
      appendToConsole(t("m.jobStarted", { n }));
      emitProgress();
    } catch (e) {
      streamState.isRunning = false;
      streamState.onMachine = false;
      appendToConsole(t("m.jobStartFailed", { e: t("m.why." + String(e)) !== "m.why." + String(e) ? t("m.why." + String(e)) : String(e) }));
      emitProgress();
    }
    return;
  }

  // ---- DEMO ohne Maschine ----
  if (epoch !== startEpoch || streamState.isRunning) return; // inzwischen Stopp gedrückt bzw. schon gestartet
  appendToConsole(t("stream.simulated"));
  if (resumeFrom > 0) streamState.currentLine = resumeFrom;
  streamState.isRunning = true;
  streamState.shouldStop = false;
  emitProgress();
  appendToConsole(t("stream.started"));
  while (streamState.currentLine < streamState.totalLines && !streamState.shouldStop) {
    while (streamState.isPaused && !streamState.shouldStop) await sleep(200);
    if (streamState.shouldStop) break;
    const line = streamState.loadedLines[streamState.currentLine];
    const code = line.replace(/\([^)]*\)/g, "").replace(/;.*$/, "").trim().toUpperCase();
    streamState.currentLine++;
    if (/^M0?[01]$/.test(code)) {
      // Werkzeugwechsel auch im Demo zeigen
      streamState.isPaused = true;
      appendToConsole(t("stream.toolChange", { note: (line.match(/\(([^)]*)\)/) || [])[1] || "" }));
    }
    emitProgress();
    await sleep(30);
  }
  appendToConsole(streamState.shouldStop ? t("stream.aborted") : t("stream.finished"));
  const aborted = streamState.shouldStop;
  streamState.isRunning = false;
  streamState.isPaused = false;
  emitProgress();
  emitDone(aborted, true);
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

function updateJobDisplay() {
  const prozent = streamState.totalLines > 0 ? Math.round((streamState.currentLine / streamState.totalLines) * 100) : 0;
  const bar = document.getElementById("job-progress-bar");
  const label = document.getElementById("job-progress-label");
  if (bar) (bar as HTMLElement).style.width = `${prozent}%`;
  if (label) {
    label.textContent = streamState.totalLines
      ? `${streamState.currentLine} / ${streamState.totalLines} (${prozent}%)` + (streamState.isPaused ? " · " + t("rp.pause") : "")
      : t("rp.noJob");
  }
  const pauseBtn = document.getElementById("btn-job-pause");
  if (pauseBtn) pauseBtn.classList.toggle("active", streamState.isPaused);
}

function sleep(ms: number): Promise<void> {
  return new Promise(resolve => setTimeout(resolve, ms));
}
