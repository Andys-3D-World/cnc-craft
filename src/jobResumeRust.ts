/**
 * JOB FORTSETZEN IN RUST (src-tauri/src/jobresume.rs)
 *
 * Den Vorspann zum Fortsetzen (Zustand herstellen, dann der Job ab der Zeile) baut in der App Rust (resumeInRust) – für die
 * Anzeige im Fortsetzen-Fenster und beim Start; gestartet wird mit seinem Vorspann. Lehnt Rust ab (relative Maße, G92 …),
 * kommt dieselbe Meldung wie im Fenster. Ohne Rust, bei sehr langen Jobs oder wenn Rust scheitert, baut das Fenster
 * (buildResume). Rust schickt dabei nichts an die Maschine. Die Sprungmarken beim Laden vergleicht Rust weiter nur (checkMarks).
 */
import { checkImport, importInApp, readInRust } from "./importers/importRust";
import { buildResume, resumeMarks, type ResumeMark, type ResumePlan } from "./jobResume";
import { rustNowReady, rustOnly } from "./wasm/rustNow";
import { t } from "./i18n/i18n";

const MAX_LINES = 50000, MAX_TEXT = 4_000_000, NOW_TEXT = 2_000_000, WAIT_MS = 800;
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

/**
 * Sprungmarken beim Laden: Rust (im Fenster als WebAssembly) und das Fenster lesen beide; Rusts Marken gelten, wenn sie
 * genau gleich sind (ab ihnen wird fortgesetzt). Ohne WebAssembly: das Fenster, Rust in der App vergleicht später
 */
export function marksNow(content: string): ResumeMark[] {
  // sehr groß (das Fenster soll nicht auf die Übergabe warten) oder ohne WebAssembly: das Fenster, Rust vergleicht später
  if (content.length > NOW_TEXT || !rustNowReady()) { const m = resumeMarks(content); checkMarks(content, m); return m; }
  return rustOnly("job_resume_check", { job: { op: "marks", content } }, "resumeMarks", (r: unknown) => r, Array.isArray);
}

/** Sprungmarken beim Laden mit Rust vergleichen; wartet nicht */
export function checkMarks(content: string, marks: ResumeMark[]) {
  if (!importInApp() || content.length > MAX_TEXT) return;
  checkImport("job_resume_check", { job: { op: "marks", content } }, marks.map(m => ({ line: m.line, label: m.label })));
}

const RUST_MAX_LINES = 300_000;

/** Vorspann bauen: in der App Rust, sonst das Fenster. Wirft wie buildResume einen Fehler mit key/n und übersetztem Text */
export async function resumeInRust(lines: string[], from: number, mode: string, activeWcs: string): Promise<ResumePlan> {
  if (!importInApp() || lines.length > RUST_MAX_LINES) return buildResume(lines, from, mode as any, activeWcs);
  type Ans = ResumePlan | { error: string; n: number | null };
  const r = await readInRust<Ans | null>("job_resume_check", { job: { op: "build", lines, from, mode, activeWcs } }, () => null, {
    usable: x => !!x && ("error" in x ? typeof x.error === "string"
      : Array.isArray(x.pre) && Array.isArray(x.rest) && x.rest.length > 0 && [...x.pre, ...x.rest].every(l => typeof l === "string") && !!x.pos && typeof x.spindle === "string")
  });
  if (!r) return buildResume(lines, from, mode as any, activeWcs);
  if ("error" in r) {
    const n = typeof r.n === "number" ? r.n : null;
    throw Object.assign(new Error(t(r.error, n === null ? undefined : { n })), { key: r.error, n });
  }
  return { ...r, toolNote: r.toolNote ?? "" };
}
