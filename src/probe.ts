/**
 * ANTAST-ROUTINE – nur noch die Hülle. Die Abläufe selbst sind in Rust (src-ui/pseq.rs): schnell suchen, 2 mm zurück,
 * langsam messen (Software-Antasten mit Jog-Fahrten und Entprellung statt G38.2), Hochfahren, der Wächter
 * (Kontakt, aber die Maschine fährt weiter / Z fährt beim Antasten nach oben → sofort Halt + Reset), Abbruch von außen
 * und der Anschluss für X/Y antasten.
 *
 * Hier bleibt, was andere Teile mitlesen oder schon beim Laden brauchen: die Einstellungen (probeSettings), der
 * Wächter-Zustand (guard), die Meldungs-Ausgabe und das Abhören der Statusberichte. Gesendet wird nur über
 * sendAndWait / realtime aus machine.ts – wie bisher.
 * Ohne geladene Rust-Oberfläche fährt nichts: step/settled/touch geben false zurück, abortProbe schickt den
 * Jog-Abbruch dann selbst.
 */
import { t } from "./i18n/i18n";
import { machine, MACHINE_EVENT, sendAndWait, errorText, realtime, RT, addBeforeSwitch } from "./machine";
import { rustUiNow } from "./rustUi";
import type { XYIO } from "./xyProbe";

const KEY = "cnc_craft_probe";
export const LIFT_MAX = 30;

export interface ProbeSettings {
  plate: number;      // Dicke der Tasterplatte (mm)
  sx: number; sy: number; // Sensor-Position (Maschinenkoordinaten, mm)
  sensorH: number;    // Höhe des Messpunkts über dem Bett (mm)
  material: number;   // Materialstärke (mm) – Z = 0 auf der Oberseite
  travel: number;     // höchstens so weit runter suchen (mm)
  fast: number;       // Suchvorschub (mm/min)
  slow: number;       // Mess-Vorschub (mm/min)
  lift: number;       // so weit vor/nach dem Messen hochfahren (mm)
  sensorSet: number;  // 1 = Sensor-Platz wurde festgelegt (sonst fährt „Werkzeug messen“ nicht los)
  mx: number; my: number;   // Höhenkarte: Größe des Bereichs (mm)
  mnx: number; mny: number; // Höhenkarte: Punkte in X / Y
  hop: number;        // Höhenkarte: so weit nach jedem Punkt hoch (mm)
  mzero: number;      // Höhenkarte: 1 = am ersten Punkt Z = 0 setzen
  // ---- Werkzeugwechsel (toolChange.ts) ----
  tcMode: number;     // 0 = von Hand (nur Hinweis), 1 = fester Sensor, 2 = mobile Tastplatte
  tcSafe: number;     // sichere Höhe (Maschinen-Z) – es wird nur hoch-, nie runtergefahren
  tcLift: number;     // Anheben beim Wechsel: 0 = auf tcSafe, 1 = ganz nach oben (unter den Endschalter), 2 = nicht (nur „von Hand“),
                      // 3 = auf tcWorkZ über dem Werkstück-Nullpunkt (geht auch ohne Referenzfahrt)
  tcWorkZ: number;    // Höhe über dem Werkstück-Nullpunkt (mm) für tcLift 3 (und Ersatz für 1 ohne Referenzfahrt)
  tcSz: number;       // Maschinen-Z, bis zu der über dem Sensor zügig runtergefahren wird (≥ tcSafe = gar nicht)
  tcTravel: number;   // höchste Antast-Distanz beim Werkzeugwechsel (mm)
  tcPos: number;      // 0 = XY bleibt, 1 = zur Wechselposition fahren
  tcX: number; tcY: number; // Wechselposition (Maschinenkoordinaten)
  tcFeed: number;     // Fahrt zwischen Positionen (mm/min)
  tcM6: number;       // G-Code: 1 = Werkzeugwechsel als „M6 T<n>“ statt „M0“
  // ---- Nachmessen bei langen Jobs (Wärmegang, toolChange.ts runDrift) ----
  drOn: number;       // 1 = Mess-Punkte in den G-Code (Standard 0 = aus)
  drMin: number;      // alle so viele Minuten (geschätzte Laufzeit)
}
const DEF: ProbeSettings = { plate: 20, sx: 0, sy: 0, sensorH: 30, material: 10, travel: 50, fast: 200, slow: 25, lift: 10, sensorSet: 0,
  mx: 100, my: 100, mnx: 5, mny: 5, hop: 3, mzero: 1,
  tcMode: 0, tcSafe: -2, tcLift: 0, tcWorkZ: 40, tcSz: -2, tcTravel: 80, tcPos: 0, tcX: 0, tcY: 0, tcFeed: 1500, tcM6: 0,
  drOn: 0, drMin: 60 };

function load(): ProbeSettings {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    const o: any = { ...DEF };
    for (const k of Object.keys(DEF)) if (s[k] !== undefined && Number.isFinite(Number(s[k]))) o[k] = Number(s[k]);
    o.lift = Math.min(LIFT_MAX, Math.max(0, o.lift)); // früher ging auch mehr (100 mm fuhr gegen den Endschalter)
    return o;
  } catch { return { ...DEF }; }
}
/** Die Einstellungen (ein Objekt für alle – Änderungen danach mit saveProbe() speichern) */
export const probeSettings: ProbeSettings = load();
export function saveProbe() { try { localStorage.setItem(KEY, JSON.stringify(probeSettings)); } catch { /* egal */ } }

let log: (s: string) => void = () => {};
export function setProbeLog(fn: (s: string) => void) { log = fn; }

export const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));

/** probing = gerade läuft die Suche nach unten (dann darf Z nicht steigen, Kontakt beendet die Fahrt selbst) */
/** away = gerade weg vom Kontakt hochfahren (Taster darf da noch geschlossen sein) */
export const guard = { on: false, probing: false, away: false, /** X/Y antasten (xyProbe.ts): reagiert selbst auf jeden Kontakt */ own: false, z0: 0, hits: 0, tripped: "" as "" | "noStop" | "wrongDir", timer: 0 };

/** Rust-Teil (beim ersten Gebrauch angemeldet – beim Laden dieser Datei gibt es die Rust-Oberfläche noch nicht) */
let host: any = null;
function rs(): any | null {
  const ui = rustUiNow();
  if (!ui?.pseq_init) return null;
  if (!host) {
    host = {
      t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (m: string) => log(m),
      machine, sendAndWait, realtime, RT, errorText, guard, settings: probeSettings, MACHINE_EVENT,
    };
    ui.pseq_init(host);
  }
  return ui;
}

/** Laufende Antast-Fahrt sofort beenden (Jog-Abbruch); danach schickt die Routine keine Zeile mehr */
export function abortProbe(sendCancel = true) {
  try { const r = rs(); if (r) { r.pseq_abort(sendCancel); return; } } catch { /* unten selbst abbrechen */ }
  if (sendCancel && machine.connected) realtime(RT.jogCancel).catch(() => undefined);
}
export const probeAborted = (): boolean => rs()?.pseq_aborted() ?? true;
// andere Maschine ausgewählt: die Fahrten gingen sonst dorthin
addBeforeSwitch(async () => { if (guard.on) abortProbe(true); });

/** Warten, bis die Maschine steht (Idle) und ein frischer Statusbericht da ist */
export const settled = (timeoutMs = 60000): Promise<boolean> => rs()?.pseq_settled(timeoutMs) ?? Promise.resolve(false);
/** Eine Zeile schicken; false (mit Meldung) bei Fehler/Alarm/Abbruch */
export const step = (line: string, timeoutMs = 10000): Promise<boolean> => rs()?.pseq_step(line, timeoutMs) ?? Promise.resolve(false);

// Wächter: bei jedem neuen Statusbericht prüfen
window.addEventListener(MACHINE_EVENT, (e: Event) => { if ((e as CustomEvent).detail?.type === "status" && guard.on) rs()?.pseq_report(); });
export const startGuard = () => { rs()?.pseq_start_guard(); };
export const stopGuard = () => { rs()?.pseq_stop_guard(); };
/** Läuft gerade ein Antast-Ablauf? (Gamepad: dann nicht dazwischenfahren) */
export const probeRunning = () => guard.on;

/** frischen Statusbericht abwarten (nach „?“), höchstens 400 ms */
export const freshStatus = (): Promise<void> => rs()?.pseq_fresh_status() ?? Promise.resolve();
/** Z relativ nach unten bis Kontakt (schnell suchen, 2 mm zurück, langsam messen): Maschinen-Z oder null. quiet = keine Zwischenmeldungen */
export const touchAt = (travel: number, quiet = false): Promise<number | null> => rs()?.pseq_touch_at(travel, quiet) ?? Promise.resolve(null);
/** extra: so viel weiter suchen (z. B. weil vorher hochgefahren wurde) */
export const touch = (extra = 0): Promise<boolean> => rs()?.pseq_touch(extra) ?? Promise.resolve(false);
/** relativ um lift hochfahren; fromContact = direkt nach dem Antasten (Taster ist noch geschlossen) */
export const liftUp = (fromContact = false): Promise<boolean> => rs()?.pseq_lift_up(fromContact) ?? Promise.resolve(false);
/** Vor der Fahrt zum Sensor knapp unter die obere Grenze: gefahrene mm oder null bei Fehler */
export const preLift = (): Promise<number | null> => rs()?.pseq_pre_lift() ?? Promise.resolve(null);

/** Anschluss an die Maschine für X/Y antasten (xyProbe.ts) */
export const xyIO: XYIO = {
  jog: (dx, dy, feed) => rs()?.pseq_xy_jog(dx, dy, feed) ?? Promise.resolve(false),
  status: () => rs()?.pseq_xy_status() ?? Promise.resolve(null),
  cancel: () => realtime(RT.jogCancel),
  aborted: () => rs()?.pseq_xy_aborted() ?? true,
  now: () => performance.now(),
};

/** G90 ohne Konsolen-Zeile (nach jedem Ablauf: nie im relativen Modus stehen lassen) */
export const sendG90Quiet = (): Promise<void> => rs()?.pseq_g90_quiet() ?? Promise.resolve();
