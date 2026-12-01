/**
 * JOB FORTSETZEN IN RUST (src-tauri/src/jobresume.rs)
 *
 * Den Vorspann zum Fortsetzen (Zustand herstellen, dann der Job ab der Zeile) baut nur Rust – für die Anzeige im
 * Fortsetzen-Fenster und beim Start; gestartet wird mit seinem Vorspann. In der App über die Brücke; sehr lange Jobs,
 * ohne App oder wenn die Brücke scheitert: dasselbe Rust sofort als WebAssembly (buildResume in jobResume.ts). Lehnt Rust
 * ab (relative Maße, G92 …), kommt seine Meldung. Rust schickt dabei nichts an die Maschine.
 */
import { importInApp, readInRust } from "./importers/importRust";
import { buildResume, resumeFrom, resumeMarks, resumeUsable, type ResumeAnswer, type ResumeMark, type ResumePlan } from "./jobResume";

/** Sprungmarken beim Laden – Rust (WebAssembly) */
export const marksNow = (content: string): ResumeMark[] => resumeMarks(content);

/** so lange Jobs rechnet die WebAssembly im Fenster (der ganze Text müsste zweimal über die Brücke) */
const RUST_MAX_LINES = 300_000;

/** Vorspann bauen: in der App Rust über die Brücke, sonst Rust als WebAssembly. Wirft einen Fehler mit key/n und übersetztem Text */
export async function resumeInRust(lines: string[], from: number, mode: string, activeWcs: string): Promise<ResumePlan> {
  if (importInApp() && lines.length <= RUST_MAX_LINES) {
    const r = await readInRust<ResumeAnswer | null>("job_resume_check", { job: { op: "build", lines, from, mode, activeWcs } }, () => null, { usable: resumeUsable });
    if (r) return resumeFrom(r);
  }
  return buildResume(lines, from, mode as any, activeWcs);
}
