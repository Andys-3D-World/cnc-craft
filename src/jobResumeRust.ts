/**
 * JOB FORTSETZEN IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (src-tauri/src/jobresume.rs)
 *
 * Gestartet wird immer mit dem Vorspann, den buildResume() im Fenster gebaut hat. Rust baut ihn nur zum Vergleich nach –
 * im Fortsetzen-Fenster (dort läuft kein Job) und beim Laden eines Jobs (Sprungmarken). Der Vergleich wartet kurz, damit
 * Tippen in der Zeilennummer nicht jedes Mal rechnet, und läuft nur für Jobs bis 50 000 Zeilen. Rust schickt dabei nichts
 * an die Maschine. Eine Abweichung steht nur in der Konsole. Vorschau im Browser und Tests: nichts wird geprüft.
 */
import { checkImport, importInApp } from "./importers/importRust";
import type { ResumeMark, ResumePlan } from "./jobResume";

const MAX_LINES = 50000, MAX_TEXT = 4_000_000, WAIT_MS = 800;
let pending: ReturnType<typeof setTimeout> | null = null;

/** Ergebnis (oder Fehler) von buildResume mit Rust vergleichen; wartet nicht */
export function checkResume(lines: string[], from: number, mode: string, activeWcs: string, result: ResumePlan | unknown) {
  if (!importInApp() || lines.length > MAX_LINES) return;
  const e = result as { key?: unknown; n?: unknown };
  if (result instanceof Error && typeof e.key !== "string") return;
  const job = { op: "build", lines: lines.slice(), from, mode, activeWcs };
  if (pending) clearTimeout(pending);
  pending = setTimeout(() => {
    pending = null;
    // so wie es über JSON zurückkommt (undefined fällt weg, ±Unendlich wird null)
    const want = result instanceof Error ? { error: e.key, n: typeof e.n === "number" ? e.n : null } : JSON.parse(JSON.stringify(result));
    checkImport("job_resume_check", { job }, want);
  }, WAIT_MS);
}

/** Sprungmarken beim Laden mit Rust vergleichen; wartet nicht */
export function checkMarks(content: string, marks: ResumeMark[]) {
  if (!importInApp() || content.length > MAX_TEXT) return;
  checkImport("job_resume_check", { job: { op: "marks", content } }, marks.map(m => ({ line: m.line, label: m.label })));
}
