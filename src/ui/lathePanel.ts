/** DREHBANK rechts: Knopf zum Dreh-Fenster mit kurzer Übersicht (Reiter „Objekt“) und Nullpunkt setzen (Reiter „Maschine“) */
import { t } from "../i18n/i18n";
import { state } from "../main";
import { isLathe, MODE_CHANGED } from "../machineMode";
import { latheSettings, planFromDesign, issueTexts, saveLathe } from "../lathe/latheJob";
import { openLatheDialog } from "./latheDialog";
import { machine, canCommand, sendAndWait } from "../machine";
import { probeRunning } from "../probe";
import { streamState } from "../machineStream";
import { panelHtml } from "./panelTpl";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]!));

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function lathePanelHtml(): string {
  return panelHtml("lathePanel", t);
}
// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function latheZeroHtml(): string {
  return panelHtml("latheZero", t);
}

export function initLathePanel(log: (s: string) => void, redraw: () => void) {
  // Schalter „Rust“: Übersicht und Knöpfe verdrahtet src-ui/panelsw.rs; Prüfen und Senden des Nullpunkts bleiben hier (latheZero)
  if (options.rust2d) {
    const host = {
      t: (k: string, v?: Record<string, string | number>) => t(k, v), log, redraw, state: () => state, isLathe: () => isLathe(), settings: latheSettings,
      open: (done: () => void) => openLatheDialog(log, done), save: () => saveLathe(), plan: (shapes: any[]) => planFromDesign(shapes),
      issues: (p: any) => issueTexts(p), zero: (axis: "X" | "Z") => { void latheZero(axis, log); }, modeEvent: MODE_CHANGED,
    };
    void loadRustUi().then(ui => ui?.lathe_panel_init ? ui.lathe_panel_init(host) : initLathePanelTs(log, redraw));
    return;
  }
  initLathePanelTs(log, redraw);
}

/** Nullpunkt der Drehbank: setzt nur den Wert der jetzigen Stelle, es fährt nichts */
async function latheZero(axis: "X" | "Z", log: (s: string) => void) {
  const v = parseFloat((document.getElementById(axis === "X" ? "lathe-zx" : "lathe-zz") as HTMLInputElement | null)?.value as string);
  if (!Number.isFinite(v) || (axis === "X" && !(v > 0))) { log(t("lathe.zeroBad")); return; }
  if (!machine.connected) { log(t("conn.connectFirst")); return; }
  if (probeRunning()) { log(t("pr.running")); return; }
  if (!canCommand() || (machine.job.active && !machine.job.paused) || (streamState.isRunning && !machine.job.paused) || /^(Run|Jog|Home|Alarm)/.test(machine.status.state || "")) { log(t("m.jogNotIdle", { s: esc(machine.status.state || "") })); return; }
  const o = latheSettings.out, val = axis === "X" ? (o.xMode === "dia" || o.xMode === "g7" ? v : v / 2) * o.xSign : v;
  const a = await sendAndWait(`G21 G10 L20 P0 ${axis}${val.toFixed(3)}`, 4000, true);
  log(a.ok ? t("lathe.zeroDone", { a: axis, v: val.toFixed(3) }) : t("lathe.zeroFailed"));
}

function initLathePanelTs(log: (s: string) => void, redraw: () => void) {
  const $ = (id: string) => document.getElementById(id) as any;
  const refresh = () => {
    const info = $("lathe-info");
    if (!info || !isLathe()) return;
    const s = latheSettings, own = state.shapes.filter((x: any) => s.profile.includes(x.id)).length;
    info.textContent = t("lathe.info", { d: s.job.stockD, n: s.job.ops.filter(o => o.on).length }) + "\n" + (own ? t("lathe.infoOwn", { n: own }) : t("lathe.infoAll"));
  };
  $("lathe-open")?.addEventListener("click", () => openLatheDialog(log, () => { refresh(); redraw(); }));
  $("lathe-take")?.addEventListener("click", () => {
    const ids = (state.selectedShapeIds as string[]).slice();
    latheSettings.profile = ids;
    saveLathe();
    const p = planFromDesign(state.shapes), m = issueTexts(p);
    log(ids.length ? t("lathe.taken", { n: ids.length, l: p.partLen.toFixed(1) }) : t("lathe.infoAll"));
    m.hard.slice(0, 2).forEach(x => log(`${t("log.warning")} ${x}`));
    refresh(); redraw();
  });
  $("lathe-zx-set")?.addEventListener("click", () => latheZero("X", log));
  $("lathe-zz-set")?.addEventListener("click", () => latheZero("Z", log));
  window.addEventListener(MODE_CHANGED, refresh);
  window.addEventListener("cnc-lathe-changed", refresh);
  setInterval(() => { if (isLathe() && !document.hidden) refresh(); }, 1500);
  refresh();
}
