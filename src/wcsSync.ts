/**
 * KOORDINATENSYSTEM: Abgleich mit der Steuerung (nur GRBL/grblHAL/FluidNC)
 *
 * machine.wcs      = was die Steuerung zuletzt per $G gemeldet hat ("" = unbekannt, wird beim nächsten „Idle“ gelesen)
 * machine.wcsWanted = was der Nutzer gewählt hat ("" = nie gewählt: dann wird nie etwas umgestellt, nur angezeigt)
 *
 * Nach Jobende (M30) und Reset steht GRBL wieder auf G54. Hat der Nutzer z. B. G55 gewählt, wird es wieder
 * eingestellt – sonst liefe der nächste Job an der falschen Stelle.
 * Der Ablauf ist in Rust (src-ui/wcssync.rs); hier nur die Brücke. Welches System eine Handzeile wählt, rechnet
 * nur Rust (rules.rs, ruleNow); ohne Antwort gilt das System danach als unbekannt und wird neu gelesen. Solange die Rust-Oberfläche fehlt, gilt alles als gesperrt und ein
 * Job startet nicht (ensureWcsForJob = false).
 */
import { t } from "./i18n/i18n";
import { machine, MACHINE_EVENT, sendAndWait, muteNextParserReply } from "./machine";
import { WCS_LIST, type Wcs } from "./wcs";
import { toolChangeBusy } from "./toolChange";
import { probeRunning } from "./probe";
import { macroRunning } from "./macroRun";
import { ruleNow } from "./ruleCheckRust";
import { loadRustUi, rustUiNow } from "./rustUi";

let log: (s: string) => void = () => {};
let inited = false;

const host = {
  t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => log(s), machine, sendAndWait, muteNextParserReply,
  toolChangeBusy, probeRunning, macroRunning, event: MACHINE_EVENT,
  inLine: (line: string) => ruleNow<string>(["wcsInLine", line], "", r => r === "" || (WCS_LIST as readonly string[]).includes(r)),
  // ohne Antwort: „setzt zurück“ – dann wird das System neu gelesen statt geraten
  resets: (line: string) => ruleNow<boolean>(["lineResetsWcs", line], true, r => typeof r === "boolean"),
};

function ui(): any | null {
  const u = rustUiNow();
  if (u && !inited) { inited = true; u.wcs_init(host); }
  return u;
}

export function wcsAvailable(): boolean {
  return ui()?.wcs_available() ?? false;
}

/** Darf das System gerade gelesen oder gewechselt werden? Nie während Job (auch pausiert), Antasten, Werkzeugwechsel */
export function wcsLocked(): boolean {
  return ui()?.wcs_locked() ?? true;
}

/** System lesen und, falls nötig, die Wahl des Nutzers wieder herstellen */
export async function syncWcs(): Promise<void> {
  await ui()?.wcs_sync();
}

/** Vom Nutzer gewählt (Auswahlfeld) */
export async function selectWcs(w: Wcs): Promise<void> {
  await ui()?.wcs_select(w);
}

/** Vor dem Jobstart: true = System ist bekannt und passt (oder der Nutzer hat nie eins gewählt) */
export async function ensureWcsForJob(): Promise<boolean> {
  const u = ui() ?? (await loadRustUi(), ui());
  if (!u) return false;
  return await u.wcs_ensure_for_job();
}

/** Eine von Hand geschickte Zeile (Konsole, Makro) kann das System ändern */
export function noteManualLine(line: string): void {
  ui()?.wcs_note_manual_line(line);
}

/** Falls unbekannt: beim nächsten Stillstand lesen (Verbindung, Reset, Jobende, nach dem Entsperren) */
export function initWcsSync(logFn: (s: string) => void) {
  log = logFn;
  void loadRustUi().then(() => ui());
}
