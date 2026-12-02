/**
 * JOB FORTSETZEN nach einem Abbruch (ab einer gewählten Zeile oder Form)
 *
 * Der G-Code vor der Startzeile wird nur gelesen (nicht gefahren), um den Zustand dort zu kennen:
 * Einheiten, G90/G91, Ebene, Koordinatensystem, Vorschub, Spindel/Laser (M3/M4/M5, S), Kühlung, Position.
 * Daraus entsteht ein Vorspann, der diesen Zustand sicher herstellt:
 *   Fräse:  Z auf sichere Höhe → Spindel an + Hochlaufzeit → Kühlung → XY anfahren → langsam auf Tiefe → Vorschub
 *   Laser:  Laser bleibt aus (S0) → XY anfahren → die erste Zeile bekommt die richtige Leistung (S)
 *   Plasma: nur an Stellen mit Brenner aus (mitten im Schnitt fehlt das Einstechen)
 * Wählt der Job kein Koordinatensystem selbst, gilt das gerade aktive (activeWcs, aus $G) – nie fest G54.
 * Was nicht sicher geht (G91 relativ, G92/G10 im Job), wird abgelehnt.
 * Die Zeilennummern sind die des geladenen Jobs (ohne Kommentarzeilen) – wie in der Simulation.
 *
 * Gerechnet wird nur in Rust (jobresume.rs): hier sofort als WebAssembly, in der App beim Start über die Brücke
 * (jobResumeRust.ts). Rust schickt dabei nichts an die Maschine.
 */
import { t } from "./i18n/i18n";
import type { MachineMode } from "./machineMode";
import { rustNow, rustNowRaw, rustOnly } from "./wasm/rustNow";

export interface ResumeMark { line: number; label: string }

export interface ResumePlan {
  pre: string[];          // Vorspann
  rest: string[];         // Job ab der Startzeile (erste Zeile evtl. ergänzt)
  pos: { x: number | null; y: number | null; z: number | null };
  spindle: string;        // M3 / M4 / M5
  s: number | null; f: number | null;
  toolNote: string;       // letzter Werkzeugwechsel vor der Startzeile ("" = keiner)
}

/** Antwort von Rust (jobresume.rs, op "build") */
export type ResumeAnswer = ResumePlan | { error: string; n: number | null };
/** Ist die Antwort brauchbar? (sonst wird nicht gestartet) */
export const resumeUsable = (x: any): x is ResumeAnswer => !!x && ("error" in x ? typeof x.error === "string"
  : Array.isArray(x.pre) && Array.isArray(x.rest) && x.rest.length > 0 && [...x.pre, ...x.rest].every((l: unknown) => typeof l === "string") && !!x.pos && typeof x.spindle === "string");
/** Rusts Antwort als Plan – eine Ablehnung als Fehler mit übersetztem Text (key, n) */
export function resumeFrom(r: ResumeAnswer): ResumePlan {
  if ("error" in r) {
    const n = typeof r.n === "number" ? r.n : null;
    throw Object.assign(new Error(t(r.error, n === null ? undefined : { n })), { key: r.error, n });
  }
  return { ...r, toolNote: r.toolNote ?? "" };
}

/**
 * Vorspann + restlicher Job ab Zeile "from" (0-basiert) – Rust. Wirft Error mit übersetztem Text, wenn es nicht sicher geht.
 */
export function buildResume(lines: string[], from: number, mode: MachineMode, activeWcs = ""): ResumePlan {
  const r = rustNow<ResumeAnswer>("job_resume_check", { job: { op: "build", lines, from, mode, activeWcs } });
  if (!resumeUsable(r)) throw Object.assign(new Error(t("res.noRust")), { key: "res.noRust", n: null });
  return resumeFrom(r);
}

/** Sprungmarken (Formen und Abschnitte im G-Code) – Rust */
export function resumeMarks(content: string): ResumeMark[] {
  // der Text roh nach Rust (resume_marks_now): als JSON kostete er bei großen Programmen gut 0,05 s – gleiche Antwort
  const fast = rustNowRaw<ResumeMark[]>("resume_marks_now", new TextEncoder().encode(content));
  if (Array.isArray(fast)) return fast;
  return rustOnly("job_resume_check", { job: { op: "marks", content } }, "resumeMarks", (r: unknown) => r, Array.isArray);
}
