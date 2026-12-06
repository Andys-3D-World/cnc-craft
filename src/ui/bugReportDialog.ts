/**
 * FEHLER MELDEN (aus dem ⓘ-Fenster)
 *
 *   - Kurzer Titel, was passiert ist, Schritte, was erwartet war, Bereich + wie schlimm
 *   - Zum Abwählen: Version + System, Maschine/Board/Firmware, letzte 50 Konsolenzeilen
 *     (alles bereinigt – keine IPs, WLAN-Namen/-Passwörter, Benutzernamen in Pfaden; bugReport.ts)
 *   - „Auf GitHub öffnen“: Seite „Neues Issue“ im Browser, Felder vorausgefüllt – abschicken tut der Nutzer dort
 *   - „Kopieren“: alles als Markdown in die Zwischenablage (falls der Browser nicht aufgeht)
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { openUrl } from "@tauri-apps/plugin-opener";
import { appInfo } from "../update/updater";
import { machine, lastBoardInfo } from "../machine";
import { getMachineMode } from "../machineMode";
import {
  AREAS, SEVERITIES, BugInfo, BugReport, consoleTail, issueUrl, reportMarkdown, machineText, osText, cleanText
} from "../bugReport";

/** Text der Konsole (rechts unten), so wie er dort steht */
function consoleLines(): string[] {
  return Array.from(document.querySelectorAll("#console-log p"), p => p.textContent || "");
}

function currentInfo(version: string, os: string, arch: string): BugInfo {
  const last = lastBoardInfo();
  const board = machine.info?.name || last?.name || "";
  const firmware = machine.firmware ? `${machine.firmware} ${machine.version}`.trim() : last?.firmware || "";
  const p = machine.port || "";
  const net = p.startsWith("tcp://") || /^\d+\.\d+\.\d+\.\d+/.test(p);
  return { version, os, arch, mode: getMachineMode(), board, firmware, connection: machine.connected ? (net ? "net" : "usb") : "" };
}

/** Felder des Fensters */
type Raw = { title: string; what: string; steps: string; expected: string; area: string; sev: string; sys: boolean; mach: boolean; con: boolean };

function makeReport(x: Raw, info: BugInfo, lines: string[]): BugReport {
  return {
    title: x.title, what: x.what, steps: x.steps, expected: x.expected, area: x.area, severity: x.sev,
    info: x.sys ? info : null, machine: x.mach && x.sys, consoleLines: x.con ? lines : []
  };
}

async function copyReport(r: BugReport): Promise<boolean> {
  try { await navigator.clipboard.writeText(reportMarkdown(r)); return true; } catch { return false; }
}

/** „Auf GitHub öffnen“: say = Meldung, invalid = fehlendes Feld markieren, done = Fenster schließen */
async function openIssue(r: BugReport, say: (s: string) => void, invalid: (id: string) => void, done: () => void, log: (s: string) => void) {
  if (!r.title.trim() || !r.what.trim()) {
    invalid(r.title.trim() ? "bug-what" : "bug-title");
    say(t("bug.need"));
    return;
  }
  const { url, full } = issueUrl(r);
  // passt nicht alles in die Adresse: kompletter Bericht liegt in der Zwischenablage
  if (!full && await copyReport(r)) say(t("bug.tooLong"));
  try {
    await openUrl(url);
  } catch {
    window.open(url, "_blank");
  }
  log(t("bug.log"));
  if (full) done();
}

/** Fenster aus Rust (src-ui/bug.rs); Bericht bauen, Kopieren und Öffnen bleiben hier */
export async function openBugReportDialog(log: (s: string) => void) {
  const me = await appInfo();
  const info = currentInfo(me.version, me.os, me.arch);
  const lines = consoleTail(consoleLines(), 50);
  const mt = machineText(info);
  const ui = (await loadRustUi())!;
  document.getElementById("bug-dialog-overlay")?.remove();
  const texts = Object.fromEntries([...keysWithPrefix("bug."), "dlg.cancel"].map(k => [k, t(k)]));
  let cb: ((json: string) => void) | null = null;
  const tell = (x: Record<string, unknown>) => cb?.(JSON.stringify(x));
  const rep = (raw: string) => makeReport(JSON.parse(raw) as Raw, info, lines);
  ui.open_bug_report(JSON.stringify(texts), JSON.stringify({
    areas: AREAS, sevs: SEVERITIES, n: lines.length,
    sys: `(${cleanText(me.version)} · ${osText(me.os, me.arch)})`, mach: mt ? `(${mt})` : "",
  }), {
    bind: (f: (json: string) => void) => { cb = f; },
    preview: (raw: string) => reportMarkdown(rep(raw)),
    copy: async (raw: string) => tell({ say: t(await copyReport(rep(raw)) ? "bug.copied" : "bug.copyErr") }),
    open: (raw: string) => openIssue(rep(raw), s => tell({ say: s }), id => tell({ invalid: id }), () => tell({ close: true }), log),
  });
}
