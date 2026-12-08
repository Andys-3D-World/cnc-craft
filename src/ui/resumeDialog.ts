/**
 * DIALOG „JOB FORTSETZEN“ (Reiter Maschine und Simulation)
 *
 * Startzeile wählen (Zahl, Form/Ebene aus der Liste oder „kurz vor dem Abbruch“), Vorspann ansehen, starten.
 * Ablauf: src-ui/resh.rs, Fenster: src-ui/resw.rs. Gestartet wird nur nach „Fortsetzen“ und der Rückfrage danach,
 * und zwar weiter über startStreaming (machineStream.ts). Den Vorspann baut jobresume.rs (resumeInRust).
 */
import { t } from "../i18n/i18n";
import { streamState, startStreaming } from "../machineStream";
import { resumeInRust } from "../jobResumeRust";
import { isLathe, getMachineMode } from "../machineMode";
import { machine } from "../machine";
import { loadRustUi, rustUiNow } from "../rustUi";

const H = { t, streamState, isLathe, getMachineMode, machine, resumeInRust, startStreaming, confirm: (s: string) => window.confirm(s) };

export function openResumeDialog(log: (s: string) => void, startLine?: number) {
  const now = rustUiNow();
  if (now) now.resume_open(H, log, startLine);
  else void loadRustUi().then(ui => ui!.resume_open(H, log, startLine));
}
