/**
 * Makro ausführen – der Ablauf ist in Rust (src-ui/macrun.rs): Zeile für Zeile, jede wartet auf die Antwort der Steuerung;
 * beim ersten Fehler, bei Abbruch, Verbindungsverlust, Maschinenwechsel, laufendem Job oder Alarm ist Schluss.
 * Abbrechen bleibt hier (der Stopp-Knopf darf nie auf Rust warten): Vorschub-Halt, dann Reset (wie beim Trennen während
 * eines Jobs). Den Zustand (läuft / abgebrochen) lesen beide Seiten aus `st`.
 */
import { t } from "./i18n/i18n";
import { machine, RT, sendAndWait, realtime, activeMachineId } from "./machine";
import { macroLines, type Macro } from "./macros";
import { noteManualLine } from "./wcsSync";
import { rustUiNow } from "./rustUi";

const st = { running: null as string | null, cancelled: false };

export function macroRunning(): boolean { return st.running !== null; }
export function runningMacroId(): string | null { return st.running; }

/** Ohne geladene Rust-Oberfläche läuft kein Makro (main.ts meldet das) */
export async function runMacro(m: Macro, log: (s: string) => void, changed: () => void): Promise<void> {
  const ui = rustUiNow();
  if (!ui?.macro_run) return;
  await ui.macro_run({
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log, changed, macro: m, lines: macroLines,
    machine, activeMachineId, sendAndWait, noteManualLine, st,
  });
}

/** Laufendes Makro abbrechen: was schon im Puffer der Steuerung liegt, wird mit angehalten */
export async function cancelMacro(log: (s: string) => void): Promise<void> {
  if (!st.running || st.cancelled) return;
  st.cancelled = true;
  log(t("macro.cancelled"));
  if (machine.protocol !== "grbl") return;
  try {
    await realtime(RT.hold);
    await new Promise(r => setTimeout(r, 150));
    await realtime(RT.reset);
  } catch { /* Verbindung weg: die Maschine hält von selbst */ }
}
