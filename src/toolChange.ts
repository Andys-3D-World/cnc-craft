/**
 * WERKZEUGWECHSEL MIT WERKZEUGLÄNGEN-MESSUNG (nur Fräse mit GRBL/grblHAL)
 *
 * Der Job läuft im Rust-Teil (machine.rs): bei „M0“/„M1“ und „M6 T<n>“ schickt er die Zeile NICHT, wartet, bis die
 * Maschine steht und der Puffer leer ist, und meldet „machine-job-toolchange“ ({ note, tool, m6 }). Der Job ist dann
 * angehalten (paused) – Handbefehle gehen durch, erst jobResume() schickt den Rest.
 * Hier läuft der Ablauf als Zustandsmaschine (TcState) mit der Antast-Routine aus probe.ts (kein G38.2, siehe dort):
 *
 *   Fester Sensor:   M5 → Z hoch (nur hoch, Maschinen-Z) → [noch keine Referenz: altes Werkzeug am Sensor messen]
 *                    → Wechselposition → Nutzer wechselt, klickt → am Sensor messen → Z-Nullpunkt um den
 *                    Längenunterschied verschieben (G10 L20 P0, aktives Koordinatensystem) → zurück → Nutzer bestätigt → weiter
 *   Mobile Platte:   M5 → Z hoch → [Wechselposition] → Nutzer wechselt, legt Platte unter, Klemme dran, klickt „Antasten“
 *                    → antasten → Z = Plattendicke → hoch → „Platte entfernen“ bestätigen → zurück → bestätigen → weiter
 *   Von Hand:        Z hoch (Einstellung tcLift) → Hinweis mit dem neuen Werkzeug, der Nutzer nullt selbst und
 *                    klickt „Weiter“ → zurück wie unten → weiter
 *
 * Referenz (fester Sensor): Maschinen-Z beim Kontakt des Werkzeugs, das gerade in der Spindel steckt. Nach jedem
 * Wechsel ist das neue Werkzeug die Referenz. Gelöscht bei Alarm, Reset, Trennen und Job-Ende.
 * Z neu:  aktuelles Werkstück-Z − (Kontakt neu − Kontakt alt). Ein längeres Werkzeug berührt höher → Nullpunkt wandert mit.
 *
 * Sicherheit: höchste Antast-Distanz (tcTravel) – ohne Kontakt kein Z setzen. Alarm, Reset/Not-Aus, Trennen, Stopp
 * → Fahrt sofort abbrechen, Job NICHT fortsetzen (bei Alarm/Stopp wird er beendet). Weiter geht es nur nach Klick.
 * Alle Fahrten als Jog ($J=…): die ändern den Zustand des G-Code-Programms nicht (sonst wäre danach z. B. G0 aktiv).
 * Zoll (G20) und relative Maße (G91) des Programms werden vorher gelesen ($G) und danach wiederhergestellt.
 *
 * NACHMESSEN bei langen Jobs (Wärmegang, Einstellung „Werkzeug nachmessen“, Standard aus): cam.ts setzt
 * „M0 (gc.remeasure)“ an sichere Stellen (driftPoints.ts). Dort: Spindel aus → Z hoch → messen → Z-Nullpunkt um die
 * Abweichung zur ersten Messung verschieben → zurück → Spindel an → weiter. Die erste Messung im Job ist die Referenz.
 *   Fester Sensor: läuft allein durch (nur bei großer Abweichung fragt es nach).
 *   Handtaster:    an der Wechselposition – Platte dort hinlegen (auf eine Stelle, die nicht gefräst wird),
 *                  antasten, Platte weg, bestätigen. Gemessen wird relativ (gleiche Platte, gleiche Stelle).
 *
 * Die Abläufe (Fahrten, Messen, Magazin) laufen in Rust (src-ui/tcflow.rs). Hier bleibt der Zustand für den Dialog (tc),
 * der sofortige Abbruch (tcAbort – Stopp wartet nie auf Rust), die Antworten aus dem Dialog und die Prüfung jedes
 * Magazin-Plans (goodStep).
 */
import { isLathe } from "./machineMode";
import { t, allBuiltinTexts, ascii } from "./i18n/i18n";
import { machine, MACHINE_EVENT, sendAndWait, jobResume, jobStop, setSwitchGuard } from "./machine";
import { probeSettings as s, setProbeLog, step, settled, startGuard, stopGuard, freshStatus, touchAt, liftUp, abortProbe,
  guard, sleep } from "./probe";
import { getTools } from "./toolLibrary";
import { fmtLenShort, unitName } from "./units";
import { postCtx } from "./post/postContext";
import { reportsInches } from "./units";
import { needsSteps, rackRules, runsOn, slotForTool, slotOf, type Magazine, type RackBlock, type Slot, type Step } from "./magazine";
import { rustNow } from "./wasm/rustNow";
import { parseToolNoteWith } from "./toolNote";
import { magazine, rackOn, saveMagazine, setInSpindle, slotNumber } from "./magazineStore";
import { rustUiNow } from "./rustUi";

export enum TcState {
  Idle = "idle",
  Manual = "manual",               // von Hand: nur Hinweis, Nutzer klickt „Weiter“
  Parking = "parking",             // Spindel aus, Z hoch
  MeasureRef = "measureRef",       // altes Werkzeug am Sensor messen (Referenz)
  Travel = "travel",               // fährt zur Wechselposition
  WaitSwap = "waitSwap",           // fester Sensor: Nutzer wechselt das Werkzeug
  WaitPlate = "waitPlate",         // mobile Platte: Nutzer wechselt, legt Platte unter, klickt „Antasten“
  Probing = "probing",             // misst das neue Werkzeug
  Failed = "failed",               // Messung ging nicht – Z NICHT verändert; nochmal / von Hand / abbrechen
  WaitRemovePlate = "waitRemove",  // Platte + Klemme entfernen
  Atc = "atc",                     // Magazin: legt ab / holt (magazine.ts)
  AtcStep = "atcStep",             // Magazin: wartet auf das Ja zum nächsten Schritt
  Returning = "returning",         // zurück zur Position vor dem Wechsel
  WaitResume = "waitResume",       // fertig – Nutzer bestätigt das Weitermachen
  Aborted = "aborted"              // abgebrochen, Job geht nicht weiter
}

/** Werkzeugwechsel im G-Code: „M6 T<n> (…)“ (Einstellung) oder wie bisher „M0 (…)“ */
export function toolChangeGcode(num: number, comment: string): string {
  // file for a controller with a tool table (post/postContext.ts): always with the number – a tool without one stops the export
  if (postCtx.toolTable) return `M6 T${num} ${comment}`;
  // automatisches Magazin: immer mit Nummer, sonst weiß es nicht, welches Werkzeug (nur eigene Programme, nicht Dateien für andere)
  return (s.tcM6 || (rackOn() && !postCtx.foreign)) && num > 0 ? `M6 T${num} ${comment}` : `M0 ${comment}`;
}

export interface TcTool { num: number | null; name: string; d: number | null }

export const tc = {
  state: TcState.Idle,
  tool: { num: null, name: "", d: null } as TcTool,
  note: "",
  msg: "",                 // letzter Fehler / Abbruchgrund (für den Dialog)
  delta: null as number | null,   // gemessener Längenunterschied (mm)
  zSet: null as number | null,    // gesetzter Z-Wert (Platte)
  spindle: "",             // wird beim Weitermachen wieder eingeschaltet (z. B. "M3 S12000"), "" = nichts
  ref: null as number | null,     // Referenz: Maschinen-Z beim Sensor-Kontakt des aktuellen Werkzeugs
  refBusy: false,
  kind: "change" as "change" | "drift" | "fetch",   // Werkzeugwechsel, Nachmessen (Wärmegang) oder Holen/Ablegen ohne Job
  stepText: "",                          // Magazin: der nächste Schritt in Worten
  driftRef: null as number | null,       // Nachmessen mit Handtaster: Maschinen-Z beim ersten Kontakt
  driftAt: 0                             // Zeitpunkt der letzten Messung (ms)
};

type Answer = "go" | "skip" | "cancel";
/** Gemeinsame Merker (Rust liest und schreibt mit) */
const ts = {
  pending: null as ((a: Answer) => void) | null,   // wartet auf einen Klick im Dialog
  cancelled: false,
  manualStart: null as { x: number; y: number; wz: number; gc: string } | null,   // von Hand: Lage vor dem Anheben
  noTopLogged: false,
};
let log: (s: string) => void = () => {};
const listeners: (() => void)[] = [];
export function onToolChange(fn: () => void) { listeners.push(fn); }

function set(st: TcState, msg = "") {
  tc.state = st;
  tc.msg = msg;
  listeners.forEach(f => f());
}

/** Läuft gerade ein Ablauf, der die Maschine bewegt oder auf eine Antwort wartet? (Fortsetzen/Wechseln/Antasten gesperrt) */
export function toolChangeBusy(): boolean {
  return tc.refBusy || ![TcState.Idle, TcState.Manual, TcState.Aborted].includes(tc.state);
}
/** Wartet der Ablauf gerade auf einen Klick (dann dürfen die Knöpfe im Dialog etwas tun)? */
export const tcWaiting = () => ts.pending !== null;

/** Antwort aus dem Dialog */
export function tcAnswer(a: "go" | "skip") {
  const p = ts.pending;
  ts.pending = null;
  p?.(a);
}

// ---------------------------------------------------------------------
// Werkzeug aus der Meldung erkennen
// ---------------------------------------------------------------------

/** Kommentar „WERKZEUGWECHSEL {i}: {name}, Durchmesser {d} mm …“ in irgendeiner Sprache → Name/Ø; null = kein Werkzeugwechsel */
export function parseToolNote(note: string): { name: string; d: number | null } | null {
  return parseToolNoteWith(note, allBuiltinTexts("gc.toolChange").map(ascii));
}

function toolInfo(note: string, num: number | null): TcTool {
  if (num !== null && num > 0) {
    const tl = getTools()[num - 1];
    if (tl) return { num, name: tl.name, d: tl.diameter };
  }
  const p = parseToolNote(note);
  return { num, name: p?.name || note, d: p?.d ?? null };
}

/** Ist das der Mess-Punkt „Werkzeug nachmessen“ aus cam.ts (in irgendeiner Sprache)? */
export function isDriftNote(note: string): boolean {
  return allBuiltinTexts("gc.remeasure").some(tpl => ascii(tpl) === note);
}

// ---------------------------------------------------------------------
// Abläufe in Rust (src-ui/tcflow.rs)
// ---------------------------------------------------------------------

/** Rust-Teil (beim ersten Gebrauch angemeldet) */
let host: any = null;
function rs(): any | null {
  const ui = rustUiNow();
  if (!ui?.tcf_init) return null;
  if (!host) {
    host = {
      t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (m: string) => log(m), tc, ts, machine, guard,
      get settings() { return s; }, MACHINE_EVENT,
      set: (st: TcState, msg?: string) => set(st, msg), changed: () => listeners.forEach(f => f()),
      step, settled, freshStatus, touchAt, liftUp, sleep, startGuard, stopGuard, sendAndWait, jobResume, tcAbort,
      isDriftNote, parseToolNote, toolInfo, toolChangeBusy, isLathe, toolLabel,
      rackOn, getTools, magazine, slotForTool, slotOf, runsOn, needsSteps, setInSpindle, atcBlocked, mark,
      // nur Rust plant (magazine_check); das Fenster prüft jeden Schritt (goodStep), sonst fährt nichts
      plan: (m: Magazine, slot: Slot, what: "get" | "put" | "look"): Step[] | null => {
        const r = rustNow<{ steps: Step[] }>("magazine_check", JSON.parse(JSON.stringify({ m, slot, what, env: atcEnv() })));
        return r && Array.isArray(r.steps) && r.steps.every(goodStep) ? r.steps : null;
      },
    };
    ui.tcf_init(host);
  }
  return ui;
}

/** Von Hand: doch mit der Tastplatte messen (Knopf im Dialog) */
export function tcManualPlate() { rs()?.tcf_manual_plate(); }
/** Von Hand: Weiter (Nutzer hat selbst genullt) – war angehoben, erst zurück an die alte Stelle */
export async function tcManualResume(): Promise<void> { await rs()?.tcf_manual_resume(); }

/**
 * Sofort abbrechen: Fahrt stoppen, kein Fortsetzen. stopJob = den angehaltenen Job auch beenden
 * (bei Alarm/Reset/Trennen ist er schon weg).
 */
export function tcAbort(reason: string, stopJob: boolean, sendCancel = true) {
  if (tc.state === TcState.Idle && !tc.refBusy) return;
  if (tc.state === TcState.Aborted) return;
  ts.cancelled = true;
  ts.manualStart = null;
  if (tc.state === TcState.Atc || tc.state === TcState.AtcStep) log(t("mag.log.check"));
  abortProbe(sendCancel);
  stopGuard();
  const p = ts.pending; ts.pending = null; p?.("cancel");
  tc.refBusy = false;
  set(TcState.Aborted, reason);
  log(t("tc.log.aborted", { why: reason }));
  if (stopJob && machine.connected && machine.job.active) jobStop().catch(() => undefined);
}
/** Dialog nach einem Abbruch schließen */
export function tcClose() { if (tc.state === TcState.Aborted) set(TcState.Idle); }

/** Knopf „Referenz messen“ (ohne Job): aktuelles Werkzeug am Sensor messen */
export async function measureReference(): Promise<void> { await rs()?.tcf_measure_reference(); }

// ---------------------------------------------------------------------
// Magazin (magazine.ts): ablegen und holen
// ---------------------------------------------------------------------

/** Warum die Reihe gerade nicht fahren darf ("" = darf) */
export function atcBlocked(): { why: RackBlock; n: number } {
  return rackRules(magazine(), atcEnv()).blocked;
}
function atcEnv() {
  const n = (k: string) => parseFloat(machine.settings.get(k) ?? "");
  return {
    grbl: machine.connected && machine.protocol === "grbl", firmware: machine.firmware,
    homed: ((n("$22") | 0) & 1) === 1 && machine.homeState !== "lost" && machine.homeState !== "pending",
    inches: reportsInches(machine.settings.get("$13")), sensor: s.tcMode === 1 && s.sensorSet === 1
  };
}
/** Ist das ein vollständiger Schritt (bekannte Art, alle Zahlen da)? Sonst wird Rusts Plan nicht genommen */
const fin = (...v: unknown[]) => v.every(x => typeof x === "number" && Number.isFinite(x));
function goodStep(x: any): boolean {
  if (!x || typeof x !== "object") return false;
  if (x.k === "up") return fin(x.z);
  if (x.k === "xy") return fin(x.x, x.y, x.feed) && (x.at === undefined || (x.at && fin(x.at.x, x.at.y, x.at.z)));
  if (x.k === "z") return fin(x.z, x.feed) && !!x.at && fin(x.at.x, x.at.y);
  if (x.k === "out") return typeof x.cmd === "string" && (x.what === "open" || x.what === "close") && fin(x.wait);
  return false;
}
/** Ein Vorgang ist ganz durchgelaufen (beim ersten Mal Schritt für Schritt bestätigt) */
function mark(n: number, what: "okGet" | "okPut") {
  const m = magazine();
  saveMagazine({ ...m, slots: m.slots.map(x => x.n === n ? { ...x, [what]: true } : x) });
}

export type AtcJob = "look" | "get" | "put";
/** Ohne Job: Platz anfahren, Werkzeug holen oder ablegen. Danach startet nichts von selbst. true = fertig */
export async function atcManual(what: AtcJob, n: number): Promise<boolean> {
  const r = rs();
  return r ? !!(await r.tcf_atc_manual(what, n)) : false;
}

export function toolLabel(): string {
  const w = tc.tool;
  const at = w.num ? slotNumber(getTools()[w.num - 1]?.id) : null;
  return (at !== null ? t("mag.slotN", { n: at }) + " · " : "") + (w.num ? `T${w.num} · ` : "") + (w.name || "?") + (w.d !== null ? ` · Ø ${fmtLenShort(w.d, 3)} ${unitName()}` : "");
}

export function initToolChange(logFn: (s: string) => void) {
  log = logFn;
  setProbeLog(logFn);
  setSwitchGuard(() => toolChangeBusy());
  window.addEventListener(MACHINE_EVENT, (e: Event) => {
    const { type, data } = (e as CustomEvent).detail || {};
    if (type === "job-toolchange") rs()?.tcf_job_toolchange(data);
    else if (type === "alarm") { tc.ref = null; tc.driftRef = null; tcAbort(t("tc.why.alarm", { code: data?.code ?? "" }), true); }
    else if (type === "disconnected") { tc.ref = null; tc.driftRef = null; tcAbort(t("tc.why.lost"), false, false); }
    else if (type === "welcome") { tc.ref = null; tc.driftRef = null; tcAbort(t("tc.why.reset"), false, false); }
    else if (type === "switched") tcAbort(t("tc.why.switched"), false, false);
    else if (type === "job-done") {
      tc.ref = null; tc.driftRef = null;
      if (tc.state === TcState.Manual) set(TcState.Idle);
      else tcAbort(t("tc.why.stopped"), false);
    } else if (type === "job-progress" && tc.state === TcState.Manual && !machine.job.toolChange) set(TcState.Idle);
  });
}
