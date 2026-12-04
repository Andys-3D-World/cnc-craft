/**
 * PLOTTER SECTION (right panel, machine type "Plotter") – settings, pen of the selected shapes, preview, save file
 *
 * All calculation is in Rust (src-tauri/src/plotter.rs, via plotterJob.ts). Here: the fields, the result line, the
 * preview drawn on the canvas (knife path with its swivel loops in orange, pen-up moves dashed) and saving the file.
 * HPGL (.plt) is saved here; G-code also goes the usual way (simulation, „To machine“, „Save G-code“ – cam.ts asks Rust).
 * Browser preview: no Rust → the section says „only in the app“.
 * Sending to a cutting plotter over USB/serial (plotterSend.ts, plotsend.rs): only after the button and a yes in the
 * question; Stop here and in the job bar ends the sending after one small piece (then knife up).
 */
import { t, T, tip } from "../i18n/i18n";
import { MODE_CHANGED, isPlotter } from "../machineMode";
import { app, bedSizeMm } from "../editor/editorState";
import { MM_TO_PIXEL } from "../shapeTransform";
import { fmtLenU } from "../units";
import {
  plotterSettings, setPlotterSettings, plotterJob, askPlotter, plotterWarnTexts, plotterInApp, penOf, MAX_PENS,
  PLOTTER_CHANGED, type PlotterOutput, type PlotterSettings
} from "../plotterJob";
import { SEND_BAUDS, sendBlock } from "../plotterCore";
import { sendSettings, setSendSettings, sendState, startSend, stopSend, initPlotterSend, PLOTTER_SEND_EVENT, listUsbPlotters, isUsbPort } from "../plotterSend";
import { listPorts } from "../machine";
import { askChoice } from "./unsavedDialog";
import { PROFILES } from "../machines/profiles";
import { rustDraw } from "./rustLists";

const K = MM_TO_PIXEL;
const esc = (s: string) => s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));

/** last result for the canvas preview (null = none shown) */
let shown: PlotterOutput | null = null;
let redrawFn: () => void = () => {};
let logFn: (s: string) => void = () => {};

const row = (key: string, field: string, tipKey?: string) =>
  `<div class="prop-row"${tipKey ? " " + tip(tipKey) : ""}>${T(key)}${field}</div>`;
const num = (id: string, step: string, min: string, max: string, unit = "") =>
  `<input type="number" id="${id}" step="${step}" min="${min}" max="${max}" class="prop-input"${unit ? ` data-unit="${unit}"` : ""}>`;
const check = (id: string, key: string, tipKey: string) =>
  `<label class="prop-row" style="cursor:pointer;" ${tip(tipKey)}><span>${T(key)}</span><input type="checkbox" id="${id}" style="width:auto;"></label>`;

/** Tab "Object": pen of the selected shapes (pen plotter only) */
export function plotterPenHtml(): string {
  return `
    <div class="menu-section-unified only-plotter needs-sel" id="plt-pen-sec">
      <h3 class="menu-trigger">${T("plt.penTitle")}</h3>
      <div class="menu-body rp-box">
        ${row("plt.pen", `<select id="plt-pen" class="prop-input" style="width: 150px;">${Array.from({ length: MAX_PENS }, (_, i) => `<option value="${i + 1}">${i + 1}</option>`).join("")}</select>`, "plt.penTip")}
      </div>
    </div>`;
}

/** Tab "Job": the plotter settings and the output */
export function plotterSettingsHtml(): string {
  return `
    <div class="menu-section-unified only-plotter">
      <h3 class="menu-trigger">✂️ ${T("plt.title")}</h3>
      <div class="menu-body rp-box">
        ${row("plt.kind", `<select id="plt-kind" class="prop-input" style="width: 150px;"><option value="cut">${T("plt.kind.cut")}</option><option value="pen">${T("plt.kind.pen")}</option></select>`, "plt.kindTip")}
        ${row("plt.format", `<select id="plt-format" class="prop-input" style="width: 150px;"><option value="hpgl">${T("plt.format.hpgl")}</option><option value="gcode">${T("plt.format.gcode")}</option></select>`, "plt.formatTip")}
        ${row("plt.speed", num("plt-speed", "1", "0", "2000"), "plt.speedTip")}
        <div class="plt-cut">
          ${row("plt.knifeOffset", num("plt-knife", "0.05", "0", "5"), "plt.knifeOffsetTip")}
          ${row("plt.overcut", num("plt-overcut", "0.5", "0", "20"), "plt.overcutTip")}
          ${row("plt.swivel", num("plt-swivel", "5", "0", "180", "none"), "plt.swivelTip")}
          ${check("plt-turn", "plt.turn", "plt.turnTip")}
        </div>
        ${check("plt-inner", "plt.innerFirst", "plt.innerFirstTip")}
        ${check("plt-optimize", "cam.optOrder", "cam.optOrderTip")}
        ${check("plt-join", "plt.join", "plt.joinTip")}
        ${check("plt-mirror", "plt.mirror", "plt.mirrorTip")}
        ${check("plt-swap", "plt.swap", "plt.swapTip")}
        ${check("plt-origin", "plt.origin", "plt.originTip")}
        ${check("plt-onlysel", "plt.onlySel", "plt.onlySelTip")}
        <div class="plt-gcode">
          ${row("plt.travel", num("plt-travel", "1", "0", "2000"), "plt.travelTip")}
          ${row("plt.penMode", `<select id="plt-penmode" class="prop-input" style="width: 150px;"><option value="z">${T("plt.penMode.z")}</option><option value="cmd">${T("plt.penMode.cmd")}</option></select>`, "plt.penModeTip")}
          <div class="plt-z">
            ${row("plt.zUp", num("plt-zup", "0.5", "-200", "200"), "plt.zUpTip")}
            ${row("plt.zDown", num("plt-zdown", "0.1", "-200", "200"), "plt.zDownTip")}
            ${row("plt.zFeed", num("plt-zfeed", "50", "1", "20000"))}
          </div>
          <div class="plt-cmd">
            <div class="prop-row" ${tip("plt.cmdTip")}>${T("plt.upCmd")}<textarea id="plt-upcmd" rows="1" class="prop-input" spellcheck="false" style="font-family:monospace;resize:vertical;"></textarea></div>
            <div class="prop-row" ${tip("plt.cmdTip")}>${T("plt.downCmd")}<textarea id="plt-downcmd" rows="1" class="prop-input" spellcheck="false" style="font-family:monospace;resize:vertical;"></textarea></div>
            <div class="tool-scope" style="color:var(--color-warning);">${T("plt.cmdWarn")}</div>
          </div>
          ${row("plt.dwell", num("plt-dwell", "0.05", "0", "10", "none"), "plt.dwellTip")}
        </div>
        <div style="display:flex;gap:6px;margin-top:6px;">
          <button id="plt-preview" type="button" class="btn-secondary" style="flex:1;" ${tip("plt.previewTip")}>👁 ${T("plt.preview")}</button>
          <button id="plt-save" type="button" class="btn-secondary" style="flex:1;" ${tip("plt.saveTip")}>💾 ${T("plt.save")}</button>
        </div>
        <div id="plt-result" class="tool-scope" style="white-space:pre-line;"></div>
        <div class="plt-send" style="border-top:1px solid var(--border-color);margin-top:8px;padding-top:6px;">
          <div class="prop-row" ${tip("plt.send.portTip")}>${T("plt.send.port")}<span style="display:flex;gap:4px;align-items:center;"><select id="plt-port" class="prop-input" style="width: 150px;"></select><button id="plt-ports" type="button" class="btn-secondary btn-compact" ${tip("plt.send.refreshTip")}>🔄</button></span></div>
          ${row("plt.send.baud", `<select id="plt-baud" class="prop-input" style="width: 150px;">${SEND_BAUDS.map(b => `<option value="${b}">${b}</option>`).join("")}</select>`, "plt.send.baudTip")}
          ${row("plt.send.flow", `<select id="plt-flow" class="prop-input" style="width: 150px;"><option value="software">${T("plt.send.flow.software")}</option><option value="hardware">${T("plt.send.flow.hardware")}</option><option value="none">${T("plt.send.flow.none")}</option></select>`, "plt.send.flowTip")}
          <div style="display:flex;gap:6px;margin-top:6px;">
            <button id="plt-send" type="button" class="btn-primary" style="flex:1;" ${tip("plt.send.tip")}>▶ ${T("plt.send.button")}</button>
            <button id="plt-send-stop" type="button" class="btn-secondary job-stop" ${tip("plt.send.stopTip")}>⏹ ${T("rp.stop")}</button>
          </div>
          <div id="plt-send-status" class="tool-scope"></div>
          <div class="tool-scope">${T("plt.send.note")}</div>
        </div>
        <div class="tool-scope">${T("plt.untested")}</div>
      </div>
    </div>`;
}

const el = <E extends HTMLElement>(id: string) => document.getElementById(id) as E | null;

function fill() {
  const s = plotterSettings;
  const set = (id: string, v: string | number) => { const e = el<HTMLInputElement>(id); if (e && document.activeElement !== e) e.value = String(v); };
  const box = (id: string, v: boolean) => { const e = el<HTMLInputElement>(id); if (e) e.checked = v; };
  set("plt-kind", s.kind); set("plt-format", s.format); set("plt-speed", s.speed);
  set("plt-knife", s.knifeOffset); set("plt-overcut", s.overcut); set("plt-swivel", s.swivelAngle);
  box("plt-inner", s.innerFirst); box("plt-optimize", s.optimize); box("plt-join", s.join);
  box("plt-mirror", s.mirror); box("plt-swap", s.swapXy); box("plt-origin", s.toOrigin); box("plt-turn", s.turn); box("plt-onlysel", onlySel);
  set("plt-travel", s.travelSpeed); set("plt-penmode", s.penMode);
  set("plt-zup", s.zUp); set("plt-zdown", s.zDown); set("plt-zfeed", s.zFeed);
  set("plt-upcmd", s.upCmd); set("plt-downcmd", s.downCmd); set("plt-dwell", s.dwell);
  const show = (sel: string, on: boolean) => document.querySelectorAll<HTMLElement>(sel).forEach(e => { e.style.display = on ? "" : "none"; });
  show(".plt-cut", s.kind === "cut");
  show(".plt-gcode", s.format === "gcode");
  show(".plt-z", s.penMode === "z");
  show(".plt-cmd", s.penMode === "cmd");
  show("#plt-pen-sec", s.kind === "pen");
  show(".plt-send", s.format === "hpgl");
  const save = el<HTMLButtonElement>("plt-save");
  if (save) save.textContent = `💾 ${t(s.format === "gcode" ? "plt.saveGcode" : "plt.save")}`;
}

function read(): Partial<PlotterSettings> {
  const v = (id: string) => el<HTMLInputElement>(id)?.value ?? "";
  const n = (id: string) => parseFloat(v(id).replace(",", "."));
  const b = (id: string) => !!el<HTMLInputElement>(id)?.checked;
  return {
    kind: v("plt-kind") as PlotterSettings["kind"], format: v("plt-format") as PlotterSettings["format"], speed: n("plt-speed"),
    knifeOffset: n("plt-knife"), overcut: n("plt-overcut"), swivelAngle: n("plt-swivel"),
    innerFirst: b("plt-inner"), optimize: b("plt-optimize"), join: b("plt-join"), mirror: b("plt-mirror"), swapXy: b("plt-swap"),
    toOrigin: b("plt-origin"), turn: b("plt-turn"), travelSpeed: n("plt-travel"), penMode: v("plt-penmode") as PlotterSettings["penMode"],
    zUp: n("plt-zup"), zDown: n("plt-zdown"), zFeed: n("plt-zfeed"), upCmd: v("plt-upcmd"), downCmd: v("plt-downcmd"), dwell: n("plt-dwell")
  };
}

// window-only choice (not part of the job for Rust): cut only the selected shapes
const ONLY_SEL_KEY = "cnc_craft_plotter_only_sel";
let onlySel = (() => { try { return localStorage.getItem(ONLY_SEL_KEY) === "1"; } catch { return false; } })();

function selected(): any[] {
  const st = app();
  const ids = new Set(st.selectedShapeIds);
  return st.shapes.filter((s: any) => ids.has(s.id));
}

function syncPen() {
  const sel = selected(), pen = el<HTMLSelectElement>("plt-pen");
  if (!pen || !sel.length || document.activeElement === pen) return;
  pen.value = String(penOf(sel[0]));
}

function showResult(lines: string[], bad = false) {
  const r = el("plt-result");
  if (!r) return;
  r.style.color = bad ? "var(--color-warning)" : "";
  // Schalter „Rust“: Zeilen zeichnet src-ui/jobw.rs
  if (!rustDraw("mount_lines", r, lines.map(text => ({ text })))) r.innerHTML = lines.map(esc).join("<br>");
}

/** Ask Rust; shows the result line and keeps the preview. Returns the output or null. */
async function calc(): Promise<PlotterOutput | null> {
  const shapes = onlySel ? selected() : app().shapes;
  if (onlySel && !shapes.length) { shown = null; showResult([t("plt.noSel")], true); redrawFn(); return null; }
  const { job, images } = plotterJob(shapes);
  const res = await askPlotter(job);
  if (!res.ok) { shown = null; showResult([res.no], true); redrawFn(); return null; }
  const r = res.r;
  shown = r;
  const st = r.stats;
  const lines = [t("plt.result", { n: st.paths, w: fmtLenU(st.w, 1), h: fmtLenU(st.h, 1), down: fmtLenU(st.downMm, 0) })];
  if (st.pens.length > 1) lines.push(t("plt.pens", { list: st.pens.join(", ") }));
  const warns = plotterWarnTexts(r);
  if (images) warns.unshift(t("plt.w.images", { n: images }));
  showResult([...lines, ...warns.map(w => "⚠ " + w)], warns.length > 0 && !r.text);
  redrawFn();
  return r;
}

async function saveFile() {
  const r = await calc();
  if (!r) return;
  if (!r.text) { logFn(plotterWarnTexts(r)[0] || t("gcw.noObjects")); return; }
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const { writeFile } = await import("@tauri-apps/plugin-fs");
    const ext = r.ext;
    const p = await save({
      title: t("plt.saveTitle"),
      defaultPath: `cnc-craft.${ext}`,
      filters: [{ name: t(ext === "plt" ? "plt.filterHpgl" : "plt.filterGcode"), extensions: ext === "plt" ? ["plt", "hpgl"] : ["gcode", "nc"] }]
    });
    if (!p) return;
    // the path stays exactly as the dialog gave it (only that path is allowed)
    await writeFile(String(p), new TextEncoder().encode(r.text));
    logFn(t("plt.saved", { p: String(p) }));
  } catch (e) {
    logFn(`${t("log.error")} ${e}`);
  }
}

// ---------------------------------------------------------------- sending to the plotter

async function fillPorts() {
  const sel = el<HTMLSelectElement>("plt-port");
  if (!sel) return;
  const [ports, usb] = plotterInApp() ? await Promise.all([listPorts(), listUsbPlotters()]) : [[], []];
  let want = sendSettings.port;
  sel.textContent = "";
  const add = (value: string, text: string) => { const o = document.createElement("option"); o.value = value; o.textContent = text; sel.appendChild(o); };
  add("", t("plt.send.choosePort"));
  const hex = (n: number) => n.toString(16).padStart(4, "0");
  for (const u of usb) add(u.id, t("plt.send.usb", { name: u.product, id: `${hex(u.vid)}:${hex(u.pid)}` }));
  for (const p of ports) add(p.name, p.chip ? `${p.name} (${p.chip})` : p.name);
  // a USB plotter plugged in again gets a new address: same VID:PID -> take the new id
  if (isUsbPort(want) && !usb.some(u => u.id === want)) {
    const same = usb.find(u => want.startsWith(`usb:${hex(u.vid)}:${hex(u.pid)}:`));
    if (same) { want = same.id; setSendSettings({ port: want }); }
  }
  // the remembered port, even when it is not plugged in now
  if (want && !ports.some(p => p.name === want) && !usb.some(u => u.id === want)) add(want, `${want} ${t("plt.send.missing")}`);
  sel.value = want;
}

/** what the selected port is called in the list */
function portLabel(): string {
  const sel = el<HTMLSelectElement>("plt-port");
  return sel?.selectedOptions[0]?.textContent || sendSettings.port;
}

function syncSend() {
  const st = el("plt-send-status"), go = el<HTMLButtonElement>("plt-send"), stop = el<HTMLButtonElement>("plt-send-stop");
  const block = sendBlock({ inApp: plotterInApp(), sending: sendState.sending, format: plotterSettings.format, port: sendSettings.port });
  if (go) { go.disabled = block !== null; go.title = block ? t(block) : ""; }
  if (stop) stop.disabled = !sendState.sending;
  const b = el<HTMLSelectElement>("plt-baud"), f = el<HTMLSelectElement>("plt-flow");
  if (b) b.value = String(sendSettings.baud);
  if (f) f.value = sendSettings.flow;
  // a USB printer has no baud rate and no flow control setting
  const usb = isUsbPort(sendSettings.port);
  for (const e of [b, f]) { const r = e?.closest<HTMLElement>(".prop-row"); if (r) r.style.display = usb ? "none" : ""; }
  for (const id of ["plt-port", "plt-baud", "plt-flow", "plt-ports"]) { const e = el<HTMLInputElement>(id); if (e) e.disabled = sendState.sending; }
  if (!st) return;
  if (sendState.sending) {
    const pct = sendState.total ? Math.floor((100 * sendState.sent) / sendState.total) : 0;
    st.textContent = sendState.waiting ? t("plt.send.waiting", { p: pct }) : t("plt.send.progress", { p: pct, a: sendState.sent, b: sendState.total });
  } else st.textContent = "";
}

async function sendNow() {
  const r = await calc();
  if (!r) return;
  if (!r.text || r.ext !== "plt") { logFn(plotterWarnTexts(r)[0] || t("plt.send.onlyHpgl")); return; }
  // nothing starts by itself: ask first
  const ok = await askChoice(t("plt.send.askTitle"), t("plt.send.ask", { port: portLabel(), w: fmtLenU(r.stats.w, 1), h: fmtLenU(r.stats.h, 1) }), [
    { key: "cancel", label: t("dlg.cancel"), cancel: true, primary: true },
    { key: "ok", label: t("plt.send.askOk") }
  ]);
  if (ok !== "ok") return;
  const err = await startSend(r.text);
  if (err) { logFn(err); showResult([err], true); }
  syncSend();
}

export function initPlotterPanel(redraw: () => void, log: (s: string) => void) {
  redrawFn = redraw;
  logFn = log;
  fill();
  const ids = ["plt-kind", "plt-format", "plt-speed", "plt-knife", "plt-overcut", "plt-swivel", "plt-inner", "plt-optimize", "plt-join",
    "plt-mirror", "plt-swap", "plt-origin", "plt-turn", "plt-travel", "plt-penmode", "plt-zup", "plt-zdown", "plt-zfeed", "plt-upcmd", "plt-downcmd", "plt-dwell"];
  for (const id of ids) el(id)?.addEventListener("change", () => {
    setPlotterSettings(read());
    // an old preview would show the wrong path
    if (shown) { shown = null; showResult([]); redraw(); }
  });
  window.addEventListener(PLOTTER_CHANGED, fill);
  // cutting plotter (HPGL): hide what only a GRBL machine / G-code uses
  const syncCut = () => {
    const cut = isPlotter() && plotterSettings.format === "hpgl";
    document.body.classList.toggle("plotter-cut", cut);
    if (!cut) return;
    // a hidden tab must not stay open
    if (document.querySelector('.rp-tab.active[data-rp="rp-machine"]')) document.querySelector<HTMLElement>('.rp-tab[data-rp="rp-cam"]')?.click();
    if (document.querySelector('.tab-navigation .active[data-tab="tab-sim"]')) document.querySelector<HTMLElement>('.tab-navigation [data-tab="tab-cam"]')?.click();
  };
  for (const ev of [PLOTTER_CHANGED, MODE_CHANGED]) window.addEventListener(ev, syncCut);
  syncCut();
  // a plotter profile from the machine wizard sets cutter (HPGL) or pen plotter (G-code)
  window.addEventListener("cnc-machine-profile-changed", (e: Event) => {
    const id = (e as CustomEvent).detail?.id;
    const p = PROFILES.find(x => x.id === id);
    if (p?.kind === "plotter" && p.plotter) setPlotterSettings({ kind: p.plotter.kind, format: p.plotter.format });
  });
  el("plt-onlysel")?.addEventListener("change", () => {
    onlySel = !!el<HTMLInputElement>("plt-onlysel")?.checked;
    try { localStorage.setItem(ONLY_SEL_KEY, onlySel ? "1" : "0"); } catch { /* not saved */ }
    if (shown) { shown = null; showResult([]); redrawFn(); }
  });
  el("plt-preview")?.addEventListener("click", () => { void calc(); });
  el("plt-save")?.addEventListener("click", () => { void saveFile(); });
  el("plt-pen")?.addEventListener("change", () => {
    const n = Math.round(Number(el<HTMLSelectElement>("plt-pen")!.value));
    for (const s of selected()) s.plotPen = n;
    if (shown) { shown = null; showResult([]); }
    redraw();
  });
  window.addEventListener(MODE_CHANGED, () => { if (!isPlotter() && shown) { shown = null; showResult([]); } fill(); });
  if (!plotterInApp()) showResult([t("plt.onlyApp")]);
  // sending
  initPlotterSend(log);
  void fillPorts().then(syncSend);
  el("plt-ports")?.addEventListener("click", () => { void fillPorts().then(syncSend); });
  el("plt-port")?.addEventListener("change", () => { setSendSettings({ port: el<HTMLSelectElement>("plt-port")!.value }); syncSend(); });
  el("plt-baud")?.addEventListener("change", () => { setSendSettings({ baud: Number(el<HTMLSelectElement>("plt-baud")!.value) }); syncSend(); });
  el("plt-flow")?.addEventListener("change", () => { setSendSettings({ flow: el<HTMLSelectElement>("plt-flow")!.value as any }); syncSend(); });
  el("plt-send")?.addEventListener("click", () => { void sendNow(); });
  el("plt-send-stop")?.addEventListener("click", () => stopSend());
  window.addEventListener(PLOTTER_SEND_EVENT, syncSend);
  window.addEventListener(PLOTTER_CHANGED, syncSend);
  syncSend();
}

/** after every paint: pen field follows the selection */
export function refreshPlotterPanel() {
  syncPen();
}

/** Canvas: the computed path (knife path with swivel loops) over the shapes; pen-up moves dashed */
export function drawPlotterPreview(ctx: CanvasRenderingContext2D) {
  if (!shown || !isPlotter()) return;
  const st = app(), scale = st.scale, bh = bedSizeMm().h * K;
  const sx = (x: number) => x * K * scale + st.offsetX, sy = (y: number) => (bh - y * K) * scale + st.offsetY;
  ctx.save();
  ctx.lineJoin = "round";
  ctx.lineCap = "round";
  ctx.setLineDash([4, 4]);
  ctx.strokeStyle = "rgba(120,160,255,0.7)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (const [a, b] of shown.preview.up) { ctx.moveTo(sx(a[0]), sy(a[1])); ctx.lineTo(sx(b[0]), sy(b[1])); }
  ctx.stroke();
  ctx.setLineDash([]);
  ctx.strokeStyle = "rgba(255,150,40,0.95)";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  for (const l of shown.preview.down) l.forEach((q, i) => (i ? ctx.lineTo(sx(q[0]), sy(q[1])) : ctx.moveTo(sx(q[0]), sy(q[1]))));
  ctx.stroke();
  // start of each path: small dot
  ctx.fillStyle = "rgba(255,150,40,0.95)";
  for (const l of shown.preview.down) { ctx.beginPath(); ctx.arc(sx(l[0][0]), sy(l[0][1]), 2.5, 0, Math.PI * 2); ctx.fill(); }
  ctx.restore();
}
