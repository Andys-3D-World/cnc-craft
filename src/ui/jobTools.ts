/**
 * AUFTRAG-WERKZEUGE (Reiter „Maschine“ und „Laser“)
 *
 *  - ▢ Rahmen abfahren: fährt mit ausgeschaltetem Laser einmal um den Auftrag herum,
 *    damit man sieht, ob er aufs Material passt (wie „Frame“ in LightBurn).
 *    Nimmt den geladenen Job, sonst die aktuelle Zeichnung.
 *    GRBL: G0-Fahrten in Werkstück-Koordinaten. Ruida: Maschine fährt die Ecken nacheinander an.
 *  - 💾 .rd speichern: Auftrag als Ruida-Datei (für den USB-Stick am Laser, RDWorks, LightBurn)
 */
import { save } from "@tauri-apps/plugin-dialog";
import { t } from "../i18n/i18n";
import { machine, canCommand, sendAndWait, exportRd } from "../machine";
import { streamState } from "../machineStream";
import { generateGcodeFull, type GcodeResult } from "../cam";
import { state } from "../main";
import { rotary } from "../rotary";
import { isLaser, isLathe, isPlasma } from "../machineMode";
import { openSetupSheet } from "./setupSheetDialog";
import { openToolPanel, rowCss } from "./toolPanel";
import { esc } from "../setupSheet";
import { JOB_ANCHORS, JobAnchor, extentFromHead, jobHereCommand } from "../jobOrigin";
import { activeSetup } from "../twoSidedJob";
import { loadedJobSide } from "../jobFlow";
import { viewSide } from "../editor/beds";
import { ruleSure } from "../ruleCheckRust";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const JOB_ANCHOR_KEY = "cnc_craft_job_anchor";

export interface Bounds { x0: number; y0: number; x1: number; y1: number }

/**
 * Bereich, in dem wirklich gearbeitet wird (Laser an bzw. Vorschub-Fahrten).
 * Bögen: Mittelpunkt ± Radius (etwas großzügig – für einen Rahmen genau richtig).
 */
export function jobBounds(lines: string[], laser = true): Bounds | null {
  let x = 0, y = 0, abs = true, k = 1, motion = 0, on = false, s = 0;
  let b: Bounds | null = null;
  const add = (px: number, py: number) => {
    if (!b) b = { x0: px, y0: py, x1: px, y1: py };
    else { b.x0 = Math.min(b.x0, px); b.y0 = Math.min(b.y0, py); b.x1 = Math.max(b.x1, px); b.y1 = Math.max(b.y1, py); }
  };
  for (const raw of lines) {
    const line = raw.replace(/\([^)]*\)/g, "").replace(/;.*$/, "").toUpperCase();
    if (!line.trim() || line.trim().startsWith("$")) continue;
    const w: Record<string, number> = {};
    const gs: number[] = [];
    for (const m of line.matchAll(/([A-Z])\s*([-+]?\d*\.?\d+)/g)) {
      const v = parseFloat(m[2]);
      if (m[1] === "G") gs.push(v); else w[m[1]] = v;
    }
    for (const g of gs) {
      if (g === 0 || g === 1 || g === 2 || g === 3) motion = g;
      else if (g === 90) abs = true;
      else if (g === 91) abs = false;
      else if (g === 20) k = 25.4;
      else if (g === 21) k = 1;
    }
    if ("M" in w) { if (w.M === 3 || w.M === 4) on = true; else if (w.M === 5) on = false; }
    if ("S" in w) s = w.S;
    if (gs.some(g => g === 4 || g === 10 || g === 92 || g === 28 || g === 53)) continue;
    if (!("X" in w) && !("Y" in w)) continue;
    const tx = "X" in w ? (abs ? w.X * k : x + w.X * k) : x;
    const ty = "Y" in w ? (abs ? w.Y * k : y + w.Y * k) : y;
    const working = motion !== 0 && (!laser || (on && s > 0));
    if (working) {
      add(x, y); add(tx, ty);
      if ((motion === 2 || motion === 3) && ("I" in w || "J" in w)) {
        const cx = x + (w.I || 0) * k, cy = y + (w.J || 0) * k;
        const r = Math.hypot(x - cx, y - cy);
        add(cx - r, cy - r); add(cx + r, cy + r);
      }
    }
    x = tx; y = ty;
  }
  return b;
}

/** Der geladene Job, sonst der G-Code der Zeichnung (made = sein Ergebnis mit Hinweisen; none = Meldung, wenn es keinen gibt) */
async function currentLines(): Promise<{ lines: string[]; label: string; made: GcodeResult | null; none: string }> {
  if (streamState.loadedLines.length) return { lines: streamState.loadedLines, label: streamState.label, made: null, none: "" };
  const made = await generateGcodeFull(state.shapes);
  return { lines: made.gcode ? made.gcode.split("\n") : [], label: t("sim.currentDesign"), made, none: made.none };
}

const r2 = (v: number) => (Math.round(v * 100) / 100).toFixed(2);

export async function runFrame(log: (s: string) => void) {
  if (isLathe()) { log(t("lathe.noMove")); return; }
  if (!machine.connected) { log(t("conn.connectFirst")); return; }
  if (!canCommand()) { log(t("m.why.job running")); return; }
  const job = await currentLines();
  if (job.none) { log(job.none); return; }
  // während des Wartens auf den G-Code kann sich die Lage geändert haben: noch einmal fragen, bevor sich etwas bewegt
  if (!machine.connected) { log(t("conn.connectFirst")); return; }
  if (!canCommand()) { log(t("m.why.job running")); return; }
  const b = jobBounds(job.lines, true);
  if (!b) { log(t("frame.empty")); return; }
  log(t("frame.start", { w: r2(b.x1 - b.x0), h: r2(b.y1 - b.y0), label: job.label }));
  const corners = [[b.x0, b.y0], [b.x1, b.y0], [b.x1, b.y1], [b.x0, b.y1], [b.x0, b.y0]];
  if (machine.protocol === "grbl") await sendAndWait("M5", 4000, true);
  // Drehachse an eigener A-Achse: die Querachse gehört nicht zum Teil → nur entlang der Drehachse fahren
  // (Achse entlang X: nur X; entlang Y: nur Y)
  const aAxis = rotary.on && rotary.axis === "a" && !isPlasma() && !isLathe();
  const alongY = rotary.along === "y";
  const pts = !aAxis ? corners : alongY ? [[0, b.y0], [0, b.y1], [0, b.y0]] : [[b.x0, 0], [b.x1, 0], [b.x0, 0]];
  for (const [px, py] of pts) {
    // G21: Rahmen ist in mm gerechnet – ein Zoll-Job (G20) davor lässt die Maschine sonst in Zoll
    const cmd = !aAxis ? `G21 G90 G0 X${r2(px)} Y${r2(py)}` : alongY ? `G21 G90 G0 Y${r2(py)}` : `G21 G90 G0 X${r2(px)}`;
    const a = await sendAndWait(cmd, machine.protocol === "ruida" || machine.protocol === "k40" ? 40000 : 8000, true);
    if (!a.ok) { log(t("frame.failed")); return; }
  }
  log(t("frame.done"));
}

/** Auftrag dort starten, wo der Kopf steht: Bezugspunkt wählen, dann wird nur der Nullpunkt gesetzt (jobOrigin.ts) */
export async function openJobHereDialog(log: (s: string) => void, redraw: () => void) {
  if (isLathe()) { log(t("lathe.noMove")); return; }
  if (!machine.connected) { log(t("conn.connectFirst")); return; }
  if (machine.protocol !== "grbl") { log(t("jobhere.grblOnly")); return; }
  if (rotary.on) { log(t("jobhere.noRotary")); return; }
  if (!canCommand() || machine.job.active) { log(t("m.why.job running")); return; }
  // Zweiseitig, Rückseite: X/Y-Null bleibt von der Vorderseite – ein neuer Nullpunkt würde die Seiten gegeneinander verschieben
  if (activeSetup() && (streamState.loadedLines.length ? loadedJobSide() : viewSide()) === "back") { log(t("two.jobHereBack")); return; }
  const job = await currentLines();
  if (job.none) { log(job.none); return; }
  // während des Wartens auf den G-Code kann sich die Lage geändert haben: noch einmal fragen
  if (!machine.connected) { log(t("conn.connectFirst")); return; }
  if (!canCommand() || machine.job.active) { log(t("m.why.job running")); return; }
  const laser = isLaser();
  const b = jobBounds(job.lines, laser);
  if (!b) { log(t("frame.empty")); return; }
  let anchor: JobAnchor = "bl";
  try { const v = localStorage.getItem(JOB_ANCHOR_KEY) as JobAnchor; if (JOB_ANCHORS.includes(v)) anchor = v; } catch { /* egal */ }
  const panel = openToolPanel({
    id: "job-here-panel", ico: "jobHere", title: t("jobhere.title"), ok: "✔ " + t("jobhere.run"), redraw,
    body: `
      <div style="font-size:0.8rem;color:var(--text-muted);">${t("jobhere.hint", { w: r2(b.x1 - b.x0), h: r2(b.y1 - b.y0), label: esc(job.label) })}</div>
      <div style="${rowCss}">${t("jobhere.anchor")}
        <div style="display:grid;grid-template-columns:repeat(3,28px);gap:4px;padding:5px;border:1px dashed var(--border-color);border-radius:6px;">
          ${JOB_ANCHORS.map(a => `<button type="button" class="jh-pick" data-a="${a}" aria-label="${a}" style="width:28px;height:28px;padding:0;border-radius:5px;cursor:pointer;font-size:0.6rem;">●</button>`).join("")}
        </div></div>
      <div style="font-size:0.78rem;color:var(--text-muted);">${t(laser ? "jobhere.note" : "jobhere.noteOther")}</div>`,
    rust: { body: "jobHere", data: { hint: t("jobhere.hint", { w: r2(b.x1 - b.x0), h: r2(b.y1 - b.y0), label: job.label }), anchor: t("jobhere.anchor"), note: t(laser ? "jobhere.note" : "jobhere.noteOther"), anchors: JOB_ANCHORS } },
    onChange: p => {
      p.el.querySelectorAll<HTMLButtonElement>(".jh-pick").forEach(x => {
        const on = x.dataset.a === anchor;
        x.style.border = `1px solid ${on ? "var(--accent-color)" : "var(--border-color)"}`;
        x.style.background = on ? "var(--accent-color)" : "transparent";
        x.style.color = on ? "#fff" : "var(--text-muted)";
      });
      const e = extentFromHead(b, anchor);
      p.info(t("jobhere.info", { l: r2(e.left), r: r2(e.right), d: r2(e.down), u: r2(e.up) }));
    },
    onOk: async p => {
      if (!canCommand() || machine.job.active || (machine.status.state && machine.status.state !== "Idle")) { p.info(t("m.jogNotIdle", { s: esc(machine.status.state || "") }), true); return false; }
      try { localStorage.setItem(JOB_ANCHOR_KEY, anchor); } catch { /* egal */ }
      // Nullpunkt-Befehl: Rust und Fenster bauen ihn beide, Rusts Zeile gilt nur, wenn sie gleich ist (ruleSure)
      const cmd = ruleSure(["jobHereCommand", { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 }, anchor], () => jobHereCommand(b, anchor));
      const a = await sendAndWait(cmd, 4000, true);
      if (!a.ok) { p.info(t("jobhere.failed"), true); return false; }
      log(t(laser ? "jobhere.done" : "jobhere.doneOther"));
    }
  });
  panel.el.querySelectorAll<HTMLButtonElement>(".jh-pick").forEach(x => x.addEventListener("click", () => {
    anchor = x.dataset.a as JobAnchor;
    panel.el.dispatchEvent(new Event("change"));
  }));
}

export async function saveRdFile(log: (s: string) => void) {
  const job = await currentLines();
  if (job.none) { log(job.none); return; }
  if (job.made) {
    job.made.warnings.forEach(w => log(`${t("log.warning")} ${w}`));
    job.made.notes.forEach(n => log(n));
  }
  try {
    const path = await save({ title: t("rd.save"), defaultPath: "cnc-craft.rd", filters: [{ name: "Ruida (.rd)", extensions: ["rd"] }] });
    if (!path) return;
    const info = await exportRd(job.lines, path);
    log(t("rd.saved", { p: path, parts: info.parts, w: r2(info.w), h: r2(info.h) }));
  } catch (e) {
    const k = "m.why." + String(e);
    log(t("rd.failed", { e: t(k) !== k ? t(k) : String(e) }));
  }
}

/** Schalter „Rust“: Prüfen, Rahmen, Bezugspunkt-Fenster und .rd-Ablauf laufen in Rust (src-ui/jobtoolw.rs).
 *  Senden, G-Code des Auftrags, Dateidialog und .rd-Export bleiben hier und werden über diesen host gerufen. */
export function jobToolsHost(log: (s: string) => void) {
  return {
    t, log, machine, rotary, rowCss, esc, canCommand, sendAndWait, exportRd, isLaser, isLathe, isPlasma, openToolPanel, save,
    currentLines,
    backSide: () => !!activeSetup() && (streamState.loadedLines.length ? loadedJobSide() : viewSide()) === "back",
    hereCmd: (b: Bounds, anchor: JobAnchor) => ruleSure(["jobHereCommand", { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 }, anchor], () => jobHereCommand(b, anchor)),
    redraw: () => window.dispatchEvent(new Event("cnc-redraw")),
    openSetupSheet: () => openSetupSheet(log)
  };
}

export function initJobTools(log: (s: string) => void) {
  if (!options.rust2d) { initJobToolsTs(log); return; }
  void loadRustUi().then(ui => ui?.job_tools_init ? ui.job_tools_init(jobToolsHost(log)) : initJobToolsTs(log));
}

export function initJobToolsTs(log: (s: string) => void) {
  document.getElementById("btn-job-frame")?.addEventListener("click", () => runFrame(log));
  document.getElementById("btn-job-here")?.addEventListener("click", () => openJobHereDialog(log, () => window.dispatchEvent(new Event("cnc-redraw"))));
  document.getElementById("btn-save-rd")?.addEventListener("click", () => saveRdFile(log));
  document.getElementById("btn-setup-sheet")?.addEventListener("click", () => openSetupSheet(log));
}
