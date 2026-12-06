/**
 * DIALOG „JOB FORTSETZEN“ (Reiter Maschine und Simulation)
 *
 * Startzeile wählen (Zahl, Form/Ebene aus der Liste oder „kurz vor dem Abbruch“), Vorspann ansehen, starten.
 * Die Simulation springt beim Ändern an die Stelle (Ereignis "cnc-sim-seek-line").
 * „Kurz vor dem Abbruch“: GRBL bestätigt Zeilen schon, wenn sie im Puffer liegen (bis ~15 Bewegungen) –
 * die bestätigte Zeile liegt also hinter der echten Stelle. Deshalb ein paar Zeilen früher anfangen
 * (Fräse: die Stelle wird dann nur in der Luft nachgefahren).
 */
import { t } from "../i18n/i18n";
import { streamState, startStreaming } from "../machineStream";
import { resumeInRust } from "../jobResumeRust";
import { isLathe, getMachineMode } from "../machineMode";
import { machine } from "../machine";
import { loadRustUi } from "../rustUi";

const BACK = 20; // so viele Zeilen vor der zuletzt bestätigten Zeile beginnen

type Stream = typeof streamState;
/** Was das Fenster zeigt (nur geänderte Teile): Zeile, Form, Vorspann, Warnung, Fortsetzen gesperrt */
interface ResShow { line?: string; mark?: string; pre?: string; warn?: string; okOff?: boolean }
interface ResOut { show(s: ResShow): void; isOpen(): boolean; close(): void }

export function openResumeDialog(log: (s: string) => void, startLine?: number) {
  if (isLathe()) { log(t("lathe.noResume")); return; }
  const st = streamState;
  if (!st.totalLines) { log(t("stream.noGcode")); return; }
  if (st.isRunning) { log(t("stream.alreadyRunning")); return; }
  const near = st.abortLine > 0 ? Math.max(1, st.abortLine - BACK) : -1;
  const line = Math.min(st.totalLines - 1, Math.max(1, startLine ?? (near > 0 ? near : 1)));
  // Fenster aus src-ui/resw.rs, Zeile wählen, Vorspann und Start bleiben hier
  const texts = JSON.stringify(Object.fromEntries(["res.title", "res.line", "res.mark", "res.preTitle", "res.hint", "res.go", "dlg.cancel"].map(k => [k, t(k)])));
  const data = JSON.stringify({
    total: st.totalLines, near: near > 0 ? t("res.near", { n: near + 1 }) : null, job: jobText(st),
    marks: st.marks.filter(m => m.line > 0).map(m => ({ v: String(m.line), label: `${t("res.lineShort", { n: m.line + 1 })} · ${m.label}` })),
  });
  void loadRustUi().then(ui => {
    let tell: (json: string) => void = () => {};
    let open = true;
    const ctl = resumeCtl(st, near, line, log, {
      show: s => tell(JSON.stringify(s)),
      isOpen: () => open,
      close: () => { open = false; ui!.close_resume(); },
    });
    ui!.open_resume(texts, data, {
      bind: (cb: (json: string) => void) => { tell = cb; },
      line: (v: string) => ctl.lineInput(v), mark: (v: string) => ctl.markInput(v), near: () => ctl.near(), ok: () => ctl.ok(), close: () => ctl.close(),
    });
    ctl.update();
  });
}

/** Name und Formen-Beschriftungen stammen aus Dateien -> nur als Text anzeigen */
function jobText(st: Stream) {
  return t("res.job", { name: st.label, n: st.totalLines }) + (st.abortLine > 0 ? " " + t("res.abortedAt", { n: st.abortLine }) : "");
}

/** Ablauf des Fensters: Zeile wählen, Vorspann holen, nach Rückfrage starten */
function resumeCtl(st: Stream, near: number, line0: number, log: (s: string) => void, out: ResOut) {
  let line = line0, run = 0;
  const update = async () => {
    out.show({ line: String(line + 1), mark: st.marks.some(m => m.line === line) ? String(line) : "", okOff: true }); // erst wenn der Vorspann zur gewählten Zeile da ist
    const mode = getMachineMode(), wcs = machine.protocol === "grbl" ? machine.wcs : "";
    const my = ++run, at = line;
    try {
      // in der App baut Rust den Vorspann (jobresume.rs), sonst das Fenster – derselbe wie beim Start
      const p = await resumeInRust(st.loadedLines, at, mode, wcs);
      if (my !== run || !out.isOpen()) return;
      const w: string[] = [];
      if (p.toolNote) w.push(t("res.toolNote", { note: p.toolNote }));
      if (p.pos.x === null || p.pos.y === null) w.push(t("res.noPos"));
      out.show({ pre: [...p.pre, `→ ${p.rest[0]}`, ...p.rest.slice(1, 3), "…"].join("\n"), warn: w.join(" "), okOff: false });
    } catch (e) {
      if (my !== run || !out.isOpen()) return;
      out.show({ pre: "", warn: (e as Error).message || String(e), okOff: true });
    }
    window.dispatchEvent(new CustomEvent("cnc-sim-seek-line", { detail: { line } }));
  };
  const setLine = (n: number) => { line = Math.min(st.totalLines - 1, Math.max(1, Math.round(n))); update(); };
  return {
    update,
    lineInput: (v: string) => setLine((parseFloat(v) || 2) - 1),
    markInput: (v: string) => { if (v) setLine(parseInt(v, 10)); },
    near: () => setLine(near),
    close: () => out.close(),
    ok: () => {
      if (!window.confirm(t("res.confirm", { n: line + 1 }))) return;
      out.close();
      startStreaming(() => machine.connected, log, line);
    },
  };
}
