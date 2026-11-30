/**
 * 3D-FRÄSEN – Dialog (aus dem 3D-Import: „3D-Fräsen“)
 *
 * Links: Lage und Größe auf dem Bett, Modellhöhe, Materialdicke, Werkzeug + Werte fürs Schruppen und Schlichten.
 * Rechts: 3D-Ansicht – vor dem Rechnen das Modell auf dem Bett, danach das Fräsergebnis aus dem fertigen G-Code
 * (dieselbe Materialabtrag-Simulation wie die 3D-Ansicht, view3d/carveSim.ts).
 * Gerechnet wird im App-Kern (cam3d.rs), der G-Code entsteht in cam3d.ts.
 * Mit Drehachse (Reiter Fräsen → Drehachse an): „Rundum“ (4. Achse gleichzeitig) oder „von mehreren Seiten“ –
 * Bahnen dafür in rotary3d.ts, Vorschau rundum auf dem Zylinder.
 */
import { isLathe } from "../machineMode";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t } from "../i18n/i18n";
import { Viewer3D, Mesh } from "../view3d/viewer3d";
import { carve, type CarveResult } from "../view3d/carveSim";
import { carveScene } from "../view3d/scenes";
import { MATERIALS, materialView, materialOptionsHtml } from "../materialView";
import { getTools, MillingTool } from "../toolLibrary";
import { loadGcodeFromText } from "../machineStream";
import { openFacingDialog } from "./facingDialog";
import { Job3D, Path3D, loadModel3d, computePaths3d, cancelPaths3d, gcode3d, stats3d, computeRotaryField, cutterShape } from "../cam3d";
import { cylinderCarveScene } from "../view3d/scenes";
import { cutDiameter, isBallTip, stepDia } from "../toolLibrary";
import { rotary, setRotary, applyRotary, rotaryCheck } from "../rotary";
import { axesToMachine } from "../rotaryWrap";
import { HeightField, detailLoss } from "../relief/heightField.ts";
import { RField, meshForRotary, rotateX, roughRotary, finishRotary, chainRotary, fieldPreview } from "../rotary3d";
import { pathsFromRaw, rotaryRun, turnedFromRaw } from "../rotary3dRust";
import { withPost, postedText, postFileName, postExtensions } from "../post/postExport";

const KEY = "cnc_craft_cam3d";

interface Opts {
  x0: number; y0: number; sizeX: number; sizeY: number; height: number; thick: number; keep: boolean; margin: boolean;
  rough: boolean; roughTool: string; roughDown: number; roughOver: number; allow: number;
  finish: boolean; finishTool: string; finishOver: number; dir: "x" | "y" | "xy"; tol: number; finishDown: number;
  /** Drehachse: flach (3 Achsen), rundum, von mehreren Seiten; Modell-Achse auf der Drehachse, Länge, Kern-Ø, Seiten */
  rmode: "flat" | "wrap" | "index"; raxis: 0 | 1 | 2; rlen: number; rcore: number; rsides: number; rdir: "x" | "around";
}

function esc(s: string): string {
  return s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
}

/** Vom Relief-Dialog: Lage, Materialdicke, leichtes Modell für die Ansicht und das Höhenfeld für die Detail-Warnung */
export interface ReliefPreset { x0?: number; y0?: number; thick: number; preview: Float32Array; field: HeightField }

/** Ab diesem Flächenanteil warnt der Dialog: der Kugelfräser ist zu grob für das Relief */
const COARSE_SHARE = 0.03;

/**
 * @param name  Dateiname (nur Anzeige und G-Code-Kommentar)
 * @param pos   Dreiecke (9 Werte je Dreieck), schon in der gewählten Blickrichtung: z = Höhe
 * @param relief  Relief aus Bild/Vektoren (ui/reliefDialog.ts): bleibt im Rechteck, nicht rundherum freifräsen
 */
export function openCam3D(name: string, pos: Float32Array, log: (s: string) => void, relief?: ReliefPreset) {
  if (isLathe()) { log(t("deco.onlyMill")); return; }
  document.getElementById("c3d-overlay")?.remove();
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < pos.length; i += 3) for (let a = 0; a < 3; a++) {
    const v = pos[i + a];
    if (v < lo[a]) lo[a] = v;
    if (v > hi[a]) hi[a] = v;
  }
  const span = [0, 1, 2].map(a => Math.max(0.01, hi[a] - lo[a]));
  const tools = getTools();
  const pick = (types: string[]) => tools.find(x => types.includes(x.type))?.id || tools[0]?.id || "";
  let o: Opts = {
    x0: 10, y0: 10, sizeX: +span[0].toFixed(2), sizeY: +span[1].toFixed(2), height: +span[2].toFixed(2),
    thick: Math.ceil(span[2] + 2), keep: true, margin: true,
    rough: true, roughTool: pick(["endmill", "bullnose", "facemill"]), roughDown: 0, roughOver: 0, allow: 0.5,
    finish: true, finishTool: pick(["ball", "taper"]), finishOver: 0, dir: "x", tol: 0.02, finishDown: 0,
    rmode: "flat", raxis: (span[0] >= span[1] && span[0] >= span[2] ? 0 : span[1] >= span[2] ? 1 : 2) as 0 | 1 | 2,
    rlen: 0, rcore: 6, rsides: 2, rdir: "x"
  };
  o.rlen = +span[o.raxis].toFixed(2);
  // Werte vom letzten Mal (ohne die Maße – die gehören zum Modell)
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) || "{}");
    for (const k of ["x0", "y0", "keep", "margin", "rough", "allow", "finish", "dir", "tol", "rmode", "rcore", "rsides", "rdir"] as const) if (k in saved) (o as any)[k] = saved[k];
    if (!["flat", "wrap", "index"].includes(o.rmode)) o.rmode = "flat";
    if (!(o.rsides >= 2 && o.rsides <= 12)) o.rsides = 2;
    for (const k of ["roughTool", "finishTool"] as const) if (tools.some(x => x.id === saved[k])) o[k] = saved[k];
  } catch { /* egal */ }
  // Relief: eigene Lage und Dicke, nur im Rechteck fräsen. Die gespeicherten Werte fürs nächste STL bleiben unberührt.
  const keepSaved = { x0: o.x0, y0: o.y0, margin: o.margin, rmode: o.rmode };
  if (relief) {
    o.thick = relief.thick; o.margin = false; o.rmode = "flat";
    if (relief.x0 !== undefined) o.x0 = relief.x0;
    if (relief.y0 !== undefined) o.y0 = relief.y0;
  }
  const tool = (id: string) => tools.find(x => x.id === id) || null;
  const defaults = () => {
    const r = tool(o.roughTool), f = tool(o.finishTool);
    if (r) { o.roughDown = +(r.stepZ || 1).toFixed(2); o.roughOver = +(stepDia(r) * 0.4).toFixed(2); }
    if (f) { o.finishOver = +(stepDia(f) * (isBallTip(f) ? 0.1 : 0.4)).toFixed(2); o.finishDown = +(f.stepZ || 1).toFixed(2); }
  };
  defaults();

  const toolOpts = (sel: string) => tools.map(x =>
    `<option value="${esc(x.id)}"${x.id === sel ? " selected" : ""}>${esc(x.name)} · Ø${x.diameter} · ${esc(t("tl.type." + x.type))}</option>`).join("");
  const num = (id: string, label: string, unit = "mm", step = "0.1") =>
    `<div class="dlg-row"><span>${label}</span><span class="dlg-num"><input id="${id}" type="number" step="${step}" class="prop-input"><em>${unit}</em></span></div>`;
  const ov = document.createElement("div");
  ov.id = "c3d-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:min(1100px, calc(100vw - 32px));">
      <h3>🏔 ${t("c3d.title")} <span class="dlg-hint" style="font-weight:400;">${esc(name)}</span></h3>
      <div class="c3d-grid">
        <div class="c3d-form">
          ${rotary.on ? `<div class="c3d-sec">⟳ ${t("rot.title")}</div>
          <select id="c3d-rmode" class="prop-input" style="width:100%;">
            <option value="flat">${t("r3d.mode.flat")}</option><option value="wrap">${t("r3d.mode.wrap")}</option><option value="index">${t("r3d.mode.index")}</option></select>
          <div id="c3d-rbox">
            <div class="dlg-row"><span>${t("r3d.axis")}</span><select id="c3d-raxis" class="prop-input" style="width:auto;">
              <option value="0">X</option><option value="1">Y</option><option value="2">Z</option></select></div>
            ${num("c3d-rlen", t("r3d.len"))}${num("c3d-rdia", t("rot.dia"))}${num("c3d-rcore", t("r3d.core"))}
            <div id="c3d-rsides-row">${num("c3d-rsides", t("r3d.sides"), "", "1")}</div>
            <div class="dlg-hint" id="c3d-rhint"></div>
          </div>` : `<div class="dlg-hint">⟳ ${t("r3d.offHint")}</div>`}
          <div id="c3d-flatbox">
          <div class="c3d-sec">${t("c3d.model")}</div>
          ${num("c3d-x0", t("c3d.posX"))}${num("c3d-y0", t("c3d.posY"))}
          ${num("c3d-sx", t("c3d.sizeX"))}${num("c3d-sy", t("c3d.sizeY"))}
          <label class="eng-ck"><input type="checkbox" id="c3d-keep"> ${t("c3d.keep")}</label>
          ${num("c3d-h", t("c3d.height"))}${num("c3d-t", t("c3d.thick"))}
          <label class="eng-ck" data-tip="${esc(t("c3d.marginTip"))}"><input type="checkbox" id="c3d-margin"> ${t("c3d.margin")}</label>
          </div>

          <label class="c3d-sec eng-ck"><input type="checkbox" id="c3d-rough"> ${t("c3d.rough")}</label>
          <div id="c3d-rough-box">
            <select id="c3d-rtool" class="prop-input" style="width:100%;">${toolOpts(o.roughTool)}</select>
            ${num("c3d-rdown", t("c3d.stepDown"))}${num("c3d-rover", t("c3d.stepOver"))}${num("c3d-allow", t("c3d.allow"), "mm", "0.05")}
          </div>

          <label class="c3d-sec eng-ck"><input type="checkbox" id="c3d-finish"> ${t("c3d.finish")}</label>
          <div id="c3d-finish-box">
            <select id="c3d-ftool" class="prop-input" style="width:100%;">${toolOpts(o.finishTool)}</select>
            ${num("c3d-fover", t("c3d.stepOver"), "mm", "0.05")}
            <div class="dlg-row" id="c3d-dir-row"><span>${t("c3d.dir")}</span><select id="c3d-dir" class="prop-input" style="width:auto;">
              <option value="x">${t("c3d.dirX")}</option><option value="y">${t("c3d.dirY")}</option><option value="xy">${t("c3d.dirXY")}</option></select></div>
            <div class="dlg-row" id="c3d-rdir-row"><span>${t("c3d.dir")}</span><select id="c3d-rdir" class="prop-input" style="width:auto;">
              <option value="x">${t("r3d.dirX")}</option><option value="around">${t("r3d.dirAround")}</option></select></div>
            ${num("c3d-tol", t("c3d.tol"), "mm", "0.005")}
            <div id="c3d-fdown-row">${num("c3d-fdown", t("c3d.stepDown"))}<div class="dlg-hint">${t("c3d.finishStepHint")}</div></div>
          </div>
          <div class="dlg-hint">${t("c3d.toolHint")}</div>
        </div>
        <div class="c3d-view">
          <canvas id="c3d-cv"></canvas>
          <div class="c3d-bar">
            <select id="c3d-mat" class="prop-input" style="width:auto;">${materialOptionsHtml(t)}</select>
            <span class="dlg-hint" id="c3d-info"></span>
          </div>
          <div id="c3d-warn" class="mat-beta" style="display:none;"></div>
        </div>
      </div>
      <div class="dlg-buttons">
        <button id="c3d-run" class="btn-primary">▶ ${t("c3d.compute")}</button>
        <button id="c3d-stop" class="btn-secondary" style="display:none;">■ ${t("c3d.cancel")}</button>
        <button id="c3d-load" class="btn-secondary" disabled>${t("c3d.load")}</button>
        <button id="c3d-save" class="btn-secondary" disabled>💾 ${t("c3d.save")}</button>
        <button id="c3d-face" class="btn-secondary" data-tip="${esc(t("face.btnTip"))}">🪵 ${t("face.btn")}</button>
        <button id="c3d-close" class="btn-secondary" style="margin-left:auto;">${t("dlg.close")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as E;
  const info = $<HTMLElement>("c3d-info"), warn = $<HTMLElement>("c3d-warn");
  const viewer = new Viewer3D($<HTMLCanvasElement>("c3d-cv"));
  let mat = materialView()?.id || "birch";
  $<HTMLSelectElement>("c3d-mat").value = mat;

  // Felder <-> Werte
  const fields: [string, keyof Opts][] = [["c3d-x0", "x0"], ["c3d-y0", "y0"], ["c3d-sx", "sizeX"], ["c3d-sy", "sizeY"], ["c3d-h", "height"],
    ["c3d-t", "thick"], ["c3d-rdown", "roughDown"], ["c3d-rover", "roughOver"], ["c3d-allow", "allow"], ["c3d-fover", "finishOver"],
    ["c3d-tol", "tol"], ["c3d-fdown", "finishDown"], ["c3d-rlen", "rlen"], ["c3d-rcore", "rcore"], ["c3d-rsides", "rsides"]];
  const rot = () => rotary.on ? o.rmode : "flat";
  const fill = () => {
    for (const [id, k] of fields) { const e = $(id); if (e) e.value = String(o[k]); }
    if (rotary.on) {
      $<HTMLSelectElement>("c3d-rmode").value = o.rmode;
      $<HTMLSelectElement>("c3d-raxis").value = String(o.raxis);
      $<HTMLSelectElement>("c3d-rdir").value = o.rdir;
      $("c3d-rdia").value = String(rotary.diameter);
      $<HTMLElement>("c3d-rbox").style.display = o.rmode === "flat" ? "none" : "";
      $<HTMLElement>("c3d-rsides-row").style.display = o.rmode === "index" ? "" : "none";
      $<HTMLElement>("c3d-rhint").textContent = o.rmode === "flat" ? ""
        : t(o.rmode === "wrap" ? "r3d.hintWrap" : "r3d.hintIndex") + (rotary.along === "y" ? " " + t("r3d.hintAlongY") : "");
    }
    $<HTMLElement>("c3d-flatbox").style.display = rot() === "flat" ? "" : "none";
    $<HTMLElement>("c3d-dir-row").style.display = rot() === "flat" ? "" : "none";
    $<HTMLElement>("c3d-rdir-row").style.display = rot() === "wrap" ? "" : "none";
    $<HTMLElement>("c3d-face").style.display = rot() === "flat" ? "" : "none";
    $("c3d-keep").checked = o.keep; $("c3d-margin").checked = o.margin;
    $("c3d-rough").checked = o.rough; $("c3d-finish").checked = o.finish;
    $<HTMLSelectElement>("c3d-dir").value = o.dir;
    $<HTMLElement>("c3d-rough-box").style.display = o.rough ? "" : "none";
    $<HTMLElement>("c3d-finish-box").style.display = o.finish ? "" : "none";
    $<HTMLElement>("c3d-fdown-row").style.display = o.rough ? "none" : "";
  };
  const save_ = () => { try { localStorage.setItem(KEY, JSON.stringify(relief ? { ...o, ...keepSaved } : o)); } catch { /* egal */ } };

  let paths: Path3D[] | null = null, gcode = "", running = false, run = 0, closed = false;
  /** dasselbe Programm noch einmal für den Post-Prozessor erzeugen (post/postExport.ts); null = mit Drehachse */
  let regen: (() => string) | null = null;
  const job = (): Job3D => {
    const op = (on: boolean, id: string, down: number, over: number, allow: number) => {
      const tl = tool(id);
      return on && tl ? { tool: tl, stepDown: down, stepOver: over, allowance: allow, dir: o.dir, tolerance: o.tol } : null;
    };
    return {
      place: { x0: o.x0, y0: o.y0, sizeX: o.sizeX, sizeY: o.sizeY, height: o.height }, margin: o.margin,
      rough: op(o.rough, o.roughTool, o.roughDown, o.roughOver, Math.max(0, o.allow)),
      finish: op(o.finish, o.finishTool, o.finishDown, o.finishOver, 0), name
    };
  };
  /** Relief: taugt der Schlicht-Fräser für die Details? (zwischengespeichert, Rechnung dauert einen Moment) */
  let lossCache = { key: "", share: 0, worst: 0 };
  const reliefWarnings = (): string[] => {
    const ft = o.finish ? tool(o.finishTool) : null;
    if (!ft) return [t("rlf.warnNoFinish")];
    if (!isBallTip(ft)) return [t("rlf.warnNotBall", { name: ft.name })];
    const dTip = ft.type === "taper" ? stepDia(ft) : cutDiameter(ft);
    const key = [dTip, o.sizeX, o.sizeY, o.height].join("|");
    if (lossCache.key !== key) lossCache = { key, ...detailLoss(relief!.field, o.sizeX, o.sizeY, o.height, dTip / 2) };
    if (lossCache.share < COARSE_SHARE) return [];
    return [t("rlf.warnCoarse", { name: ft.name, d: dTip, p: Math.round(lossCache.share * 100), w: lossCache.worst.toFixed(1) })];
  };
  const warnings = (): string[] => {
    const w: string[] = [];
    if (rot() !== "flat") {
      // Rundum und mehrere Seiten rechnen mit einem runden Rohling
      if (rotary.shape !== "round") return [t("r3d.needRound", { name: t("rot.shape." + rotary.shape) })];
      const R = rotary.diameter / 2;
      if (rotaryMesh().maxR > R + 1e-6) w.push(t("r3d.warnBig", { d: (rotaryMesh().maxR * 2).toFixed(1), s: rotary.diameter }));
      if (o.rcore / 2 >= R) w.push(t("r3d.warnCore"));
      if (rot() === "index" && rotary.axis !== "a") w.push(t("r3d.needA"));
      const chk = rotaryCheck();
      if (chk.block) w.push(chk.block);
      return w;
    }
    if (o.height > o.thick + 1e-6) w.push(t("c3d.warnThick"));
    const used = new Set([o.rough ? o.roughTool : "", o.finish ? o.finishTool : ""].filter(Boolean));
    for (const id of used) {
      const tl = tool(id);
      if (tl && tl.fluteLen > 0 && tl.fluteLen < o.height) w.push(t("c3d.warnFlute", { name: tl.name, l: tl.fluteLen, h: o.height }));
    }
    if (relief) w.push(...reliefWarnings());
    return w;
  };
  const showWarn = (extra: string[] = []) => {
    const w = [...warnings(), ...extra];
    warn.style.display = w.length ? "" : "none";
    warn.textContent = w.join(" ");
  };
  const buttons = () => {
    $<HTMLButtonElement>("c3d-run").style.display = running ? "none" : "";
    $<HTMLButtonElement>("c3d-stop").style.display = running ? "" : "none";
    $<HTMLButtonElement>("c3d-load").disabled = running || !gcode;
    $<HTMLButtonElement>("c3d-save").disabled = running || !gcode;
  };

  /** Modell für die Drehachse (Längsachse = X, mittig auf der Achse) – neu, wenn Achse oder Länge sich ändert.
   *  Für die Anzeige beim Einstellen rechnet das Fenster (rotaryMesh); für die Bahnen legt in der App Rust das Modell auf
   *  die Achse (rotaryMeshJob, rotary3d.rs) und ersetzt damit den Zwischenspeicher */
  let rmCache: { key: string; m: ReturnType<typeof meshForRotary>; rust?: boolean } | null = null;
  const rotaryMesh = () => {
    const key = o.raxis + "|" + o.rlen;
    if (rmCache?.key !== key) rmCache = { key, m: meshForRotary(pos, o.raxis, Math.max(0.1, o.rlen)) };
    return rmCache.m;
  };
  const rotaryMeshJob = async () => {
    const key = o.raxis + "|" + o.rlen;
    if (rmCache?.key === key && rmCache.rust) return rmCache.m;
    const rr = await rotaryRun({ kind: "mesh", axis: o.raxis, length: Math.max(0.1, o.rlen) }, pos);
    if (!rr) return rotaryMesh();
    if (o.raxis + "|" + o.rlen === key) rmCache = { key, m: { tris: rr.data, maxR: rr.head.maxR, scale: rr.head.scale }, rust: true };
    return { tris: rr.data, maxR: rr.head.maxR as number, scale: rr.head.scale as number };
  };
  const triMesh = (P: Float32Array, color: [number, number, number]): Mesh => {
    const m: Mesh = { pos: [], nrm: [], color };
    const step = Math.max(1, Math.ceil(P.length / 9 / 400_000));
    for (let i = 0; i + 8 < P.length; i += 9 * step) {
      const u = [P[i + 3] - P[i], P[i + 4] - P[i + 1], P[i + 5] - P[i + 2]], v = [P[i + 6] - P[i], P[i + 7] - P[i + 1], P[i + 8] - P[i + 2]];
      const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
      const l = Math.hypot(n[0], n[1], n[2]) || 1;
      for (let k = 0; k < 9; k += 3) { m.pos.push(P[i + k], P[i + k + 1], P[i + k + 2]); m.nrm.push(n[0] / l, n[1] / l, n[2] / l); }
    }
    return m;
  };

  /** Modell auf dem Bett (vor dem Rechnen): Oberkante = Material-Oberkante */
  const showModel = (keepView: boolean) => {
    if (rot() !== "flat") {
      viewer.setMeshes([triMesh(rotaryMesh().tris, [0.78, 0.62, 0.42])], keepView);
      info.textContent = t("c3d.hintView");
      return;
    }
    const kx = o.sizeX / span[0], ky = o.sizeY / span[1], kz = o.height / span[2];
    const T = Math.max(o.thick, o.height);
    const m: Mesh = { pos: [], nrm: [], color: [0.78, 0.62, 0.42] };
    const show = relief?.preview ?? pos;   // Relief: leichtes Modell mit Seitenwänden
    const step = Math.max(1, Math.ceil(show.length / 9 / 400_000)); // sehr große Modelle: nur jedes n-te Dreieck zeigen
    for (let i = 0; i + 8 < show.length; i += 9 * step) {
      const P = [0, 1, 2].map(k => [(show[i + k * 3] - lo[0]) * kx + o.x0, (show[i + k * 3 + 1] - lo[1]) * ky + o.y0, (show[i + k * 3 + 2] - hi[2]) * kz + T]);
      const u = [P[1][0] - P[0][0], P[1][1] - P[0][1], P[1][2] - P[0][2]], v = [P[2][0] - P[0][0], P[2][1] - P[0][1], P[2][2] - P[0][2]];
      const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
      const l = Math.hypot(n[0], n[1], n[2]) || 1;
      for (const p of P) { m.pos.push(p[0], p[1], p[2]); m.nrm.push(n[0] / l, n[1] / l, n[2] / l); }
    }
    viewer.setMeshes([m], keepView);
    info.textContent = t("c3d.hintView");
  };

  /** Fräsergebnis aus dem G-Code (Schruppen + Schlichten) */
  let preview: RField | null = null;
  const simulate = async (keepView: boolean) => {
    if (rot() !== "flat") {
      const m = MATERIALS.find(x => x.id === mat) || MATERIALS[0];
      // rundum: Fräsergebnis aus dem Höhenfeld auf dem Zylinder; mehrere Seiten: das Modell (wie es am Ende aussieht)
      if (preview) {
        // in der App rechnet Rust die Vorschau (rotary3d.rs), sonst das Fenster
        const pr = preview;
        const rp = await rotaryRun({ kind: "preview", r: rotary.diameter / 2, x0: pr.x0, dx: pr.dx, nx: pr.nx, nt: pr.nt }, pr.h);
        if (closed || !paths || preview !== pr) return; // inzwischen zu oder neu gerechnet
        const pv: CarveResult = rp ? { nx: rp.head.nx, ny: rp.head.ny, x0: rp.head.x0, y0: rp.head.y0, cell: rp.head.cell, h: rp.data, minZ: rp.head.minZ, moves: rp.head.moves }
          : fieldPreview(pr, rotary.diameter / 2);
        viewer.setMeshes(cylinderCarveScene(pv, m, rotary.diameter), keepView);
      }
      else viewer.setMeshes([triMesh(rotaryMesh().tris, [m.base[0] / 255, m.base[1] / 255, m.base[2] / 255])], keepView);
      const s = stats3d(paths!, job());
      info.textContent = t("c3d.result", { n: paths!.length, r: s.rough.toFixed(1), f: s.finish.toFixed(1), min: Math.max(1, Math.round(s.minutes)) });
      return;
    }
    const my = ++run;
    const j = job();
    const tl = [j.rough, j.finish].filter(Boolean).map(x => x!.tool) as MillingTool[];
    info.textContent = t("v3d.carving", { p: 0 });
    const res = await carve(gcode.split("\n"), tl, f => {
      if (my !== run || closed) return false;
      info.textContent = t("v3d.carving", { p: Math.round(f * 100) });
      return true;
    });
    if (my !== run || closed || !res) return;
    const m = MATERIALS.find(x => x.id === mat) || MATERIALS[0];
    viewer.setMeshes(carveScene(res, m, Math.max(o.thick, 0.2)), keepView);
    const s = stats3d(paths!, j);
    info.textContent = t("c3d.result", { n: paths!.length, r: s.rough.toFixed(1), f: s.finish.toFixed(1), min: Math.max(1, Math.round(s.minutes)) });
  };

  const stale = () => {
    if (running) return;
    if (gcode) { paths = null; gcode = ""; buttons(); }
    run++;
    showModel(true);
    showWarn();
  };

  const prog = (my: number, key: string) => (f: number) => { if (my === run && !closed) info.textContent = t(key, { p: Math.round(f * 100) }); };

  /** RUNDUM: Höhenfelder je Werkzeug → Bahnen auf der Abwicklung → G-Code → Y in A umrechnen */
  const computeWrap = async (j: Job3D, my: number) => {
    const R = rotary.diameter / 2, C = 2 * Math.PI * R, core = Math.max(0, o.rcore / 2);
    info.textContent = t("c3d.progLoad");
    await loadModel3d((await rotaryMeshJob()).tris);
    const field = async (op: NonNullable<Job3D["rough"]>, lineGap: number | null, allowance: number, key: string): Promise<RField> => {
      const r = (op.tool.type === "taper" ? stepDia(op.tool) : cutDiameter(op.tool)) / 2;
      let dx = Math.min(0.5, Math.max(0.1, r / 4));
      let nt = Math.max(36, Math.ceil(C / Math.max(0.05, lineGap ?? dx)));
      let nx = Math.ceil(o.rlen / dx) + 1;
      // höchstens 4 Mio. Punkte
      while (nx * nt > 4e6) { if (lineGap === null) nt = Math.ceil(nt * 0.8); dx *= 1.25; nx = Math.ceil(o.rlen / dx) + 1; }
      dx = o.rlen / (nx - 1);
      const h = await computeRotaryField({ ...cutterShape(op.tool), allowance, x0: 0, dx, nx, nt, core }, prog(my, key));
      return { x0: 0, dx, nx, nt, h };
    };
    let last: RField | null = null, fRough: RField | null = null, fFinish: RField | null = null;
    const head: Record<string, unknown> = { kind: "wrap", r: R }, data: Float32Array[] = [];   // Auftrag für Rust
    const fh = (f: RField) => ({ x0: f.x0, dx: f.dx, nx: f.nx, nt: f.nt });
    if (j.rough) {
      const f = await field(j.rough, Math.min(j.rough.stepOver, 0.9 * cutDiameter(j.rough.tool) / 2), j.rough.allowance, "c3d.progRough");
      if (closed || my !== run) return null;
      fRough = f;
      head.rough = { ...fh(f), stepDown: j.rough.stepDown, core, tol: 0.01 }; data.push(f.h);
      last = f;
    }
    if (j.finish) {
      const f = await field(j.finish, o.rdir === "x" ? j.finish.stepOver : null, 0, "c3d.progFinish");
      if (closed || my !== run) return null;
      const levelStep = j.rough ? 0 : j.finish.stepDown;
      fFinish = f;
      head.finish = { ...fh(f), dir: o.rdir, stepOver: j.finish.stepOver, tol: j.finish.tolerance, levelStep }; data.push(f.h);
      last = f;
    }
    // in der App rechnet Rust die Bahnen aus den Höhenfeldern (rotary3d.rs), sonst das Fenster (rotary3d.ts)
    const rr = await rotaryRun(head, ...data);
    if (closed || my !== run) return null;
    let out: Path3D[];
    if (rr) out = pathsFromRaw(rr);
    else {
      out = [];
      if (fRough && j.rough) out.push(...roughRotary(fRough, R, j.rough.stepDown, core, 0.01));
      if (fFinish && j.finish) out.push(...finishRotary(fFinish, R, o.rdir, j.finish.stepOver, j.finish.tolerance, j.rough ? 0 : j.finish.stepDown));
      chainRotary(out, R);
    }
    const flat = gcode3d(out, j, { rotary: "wrap" });
    // Bahnen sind intern (Achse entlang X) – applyRotary dreht bei Achse entlang Y selbst auf die Maschine
    const res = applyRotary(flat, rotary, "internal");
    if ("error" in res) { showWarn([res.error]); return null; }
    return { paths: out, gcode: res.gcode, preview: last };
  };

  /** MEHRERE SEITEN: je Seite das gedrehte Modell normal von oben fräsen, dazwischen A drehen */
  const computeIndex = async (j: Job3D, my: number) => {
    const R = rotary.diameter / 2, core = Math.max(0, o.rcore / 2), n = Math.round(o.rsides);
    const base = (await rotaryMeshJob()).tris;
    const rough: Path3D[] = [], fin: Path3D[] = [];
    // in der App dreht Rust das Modell für alle Seiten (rotary3d.rs), sonst das Fenster
    const degs = Array.from({ length: n }, (_, k) => (k * 360) / n);
    const rt = await rotaryRun({ kind: "rotate", degs }, base);
    const turned = rt ? turnedFromRaw(rt) : null;
    if (closed || my !== run) return null;
    for (let k = 0; k < n; k++) {
      const a = degs[k];
      const P = turned ? turned[k] : rotateX(base, a);
      const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
      for (let i = 0; i < P.length; i += 3) for (let q = 0; q < 3; q++) { lo[q] = Math.min(lo[q], P[i + q]); hi[q] = Math.max(hi[q], P[i + q]); }
      const top = hi[2];
      if (top <= core) continue; // auf dieser Seite reicht das Modell nicht über den Kern
      info.textContent = t("r3d.progSide", { k: k + 1, n });
      await loadModel3d(P);
      const side: Job3D = {
        ...j, margin: true,
        place: { x0: lo[0], y0: lo[1], sizeX: hi[0] - lo[0], sizeY: hi[1] - lo[1], height: top - lo[2] },
        // Rohteil reicht bis R über die Achse, gefräst wird quer über den ganzen Stab bis zum Kern
        stockTop: Math.max(0, R - top), floor: Math.min(-0.01, core - top), bounds: [0, -R, o.rlen, R]
      };
      const res = await computePaths3d(side, (f, stage) => {
        if (my === run && !closed) info.textContent = t("r3d.progSide", { k: k + 1, n }) + " · " + t(stage === "finish" ? "c3d.progFinish" : "c3d.progRough", { p: Math.round(f * 100) });
      });
      if (closed || my !== run) return null;
      // Höhen: Modell-Oberkante → Z 0 = Oberkante des runden Rohteils
      const dz = top - R;
      for (const p of res) {
        for (let i = 2; i < p.pts.length; i += 3) p.pts[i] += dz;
        // andersherum drehende Achse: gleiche Seite bei −Winkel
        p.top += dz; p.a = rotary.reverse && a ? -a : a;
        (p.kind === 0 ? rough : fin).push(p);
      }
    }
    const all = [...rough, ...fin];
    let g = gcode3d(all, j, { rotary: "index" });
    // Achse entlang Y: X/Y um 90° auf die Maschine drehen (X = −Y intern, Y = X intern)
    if (rotary.along === "y") g = axesToMachine(g.split("\n")).join("\n");
    return { paths: all, gcode: g, preview: null };
  };

  const compute = async () => {
    const j = job();
    if (!tools.length) { showWarn([t("c3d.noTools")]); return; }
    if (!j.rough && !j.finish) { showWarn([t("c3d.noOp")]); return; }
    running = true; paths = null; gcode = ""; preview = null; regen = null; buttons();
    const my = ++run;
    try {
      if (rot() !== "flat") {
        const w = warnings().filter(x => rotary.shape !== "round" || x === t("r3d.needA") || x === t("r3d.warnCore") || x === rotaryCheck().block);
        if (w.length) { running = false; buttons(); showWarn(); return; }
        const r = rot() === "wrap" ? await computeWrap(j, my) : await computeIndex(j, my);
        if (!r || closed || my !== run) return;
        paths = r.paths; gcode = r.gcode; preview = r.preview;
        running = false; buttons();
        log(t("c3d.done", { n: paths.length, l: gcode.split("\n").length }));
        await simulate(false);
        return;
      }
      info.textContent = t("c3d.progLoad");
      await loadModel3d(pos);
      const res = await computePaths3d(j, (f, stage) => {
        if (my === run && !closed) info.textContent = t(stage === "finish" ? "c3d.progFinish" : "c3d.progRough", { p: Math.round(f * 100) });
      });
      if (closed || my !== run) return;
      paths = res;
      gcode = gcode3d(res, j);
      regen = () => gcode3d(res, j);
      running = false; buttons();
      log(t("c3d.done", { n: res.length, l: gcode.split("\n").length }));
      await simulate(false);
    } catch (e) {
      running = false; buttons();
      if (closed) return;
      const msg = String((e as any)?.message ?? e);
      const inApp = !!(window as any).__TAURI_INTERNALS__;
      info.textContent = msg.includes("cancelled") ? t("c3d.cancelled") : !inApp ? t("c3d.needApp") : t("c3d.error", { e: msg });
    }
  };

  fill(); showWarn(); showModel(false); buttons();

  for (const [id, k] of fields) $(id)?.addEventListener("change", () => {
    let v = parseFloat($(id).value);
    if (k === "rsides") v = Math.round(v);
    const min = k === "x0" || k === "y0" || k === "allow" ? (k === "allow" ? 0 : -1e6) : k === "rcore" ? 0 : k === "rsides" ? 2 : 0.001;
    if (!Number.isFinite(v) || v < min || (k === "rsides" && v > 12)) { $(id).value = String(o[k]); return; }
    const old = o[k] as number;
    (o as any)[k] = v;
    // Seitenverhältnis halten
    if (o.keep && (k === "sizeX" || k === "sizeY")) {
      const f = v / old;
      if (k === "sizeX") o.sizeY = +(o.sizeY * f).toFixed(2); else o.sizeX = +(o.sizeX * f).toFixed(2);
      fill();
    }
    save_(); stale();
  });
  for (const [id, k] of [["c3d-keep", "keep"], ["c3d-margin", "margin"], ["c3d-rough", "rough"], ["c3d-finish", "finish"]] as [string, keyof Opts][]) {
    $(id).addEventListener("change", () => { (o as any)[k] = $(id).checked; fill(); save_(); stale(); });
  }
  // Rohteil vorher beidseitig planen (gegen Verzug); danach ist das Material dünner
  $<HTMLButtonElement>("c3d-face").onclick = () => openFacingDialog(
    { x0: o.x0, y0: o.y0, w: o.sizeX, h: o.sizeY, thick: o.thick, height: o.height }, log,
    depth => { o.thick = +Math.max(0.1, o.thick - 2 * depth).toFixed(2); fill(); save_(); stale(); });
  $<HTMLSelectElement>("c3d-rtool").addEventListener("change", e => {
    o.roughTool = (e.target as HTMLSelectElement).value;
    const r = tool(o.roughTool);
    if (r) { o.roughDown = +(r.stepZ || 1).toFixed(2); o.roughOver = +(stepDia(r) * 0.4).toFixed(2); }
    fill(); save_(); stale();
  });
  $<HTMLSelectElement>("c3d-ftool").addEventListener("change", e => {
    o.finishTool = (e.target as HTMLSelectElement).value;
    const f = tool(o.finishTool);
    if (f) { o.finishOver = +(stepDia(f) * (isBallTip(f) ? 0.1 : 0.4)).toFixed(2); o.finishDown = +(f.stepZ || 1).toFixed(2); }
    fill(); save_(); stale();
  });
  if (rotary.on) {
    $<HTMLSelectElement>("c3d-rmode").addEventListener("change", e => { o.rmode = (e.target as HTMLSelectElement).value as Opts["rmode"]; fill(); save_(); stale(); showModel(false); });
    $<HTMLSelectElement>("c3d-raxis").addEventListener("change", e => {
      o.raxis = +(e.target as HTMLSelectElement).value as 0 | 1 | 2; o.rlen = +span[o.raxis].toFixed(2); fill(); save_(); stale(); showModel(false);
    });
    $<HTMLSelectElement>("c3d-rdir").addEventListener("change", e => { o.rdir = (e.target as HTMLSelectElement).value === "around" ? "around" : "x"; save_(); stale(); });
    $("c3d-rdia").addEventListener("change", () => { const v = parseFloat($("c3d-rdia").value); if (v > 0) setRotary({ diameter: v }); fill(); stale(); });
  }
  $<HTMLSelectElement>("c3d-dir").addEventListener("change", e => { o.dir = (e.target as HTMLSelectElement).value as Opts["dir"]; save_(); stale(); });
  $<HTMLSelectElement>("c3d-mat").addEventListener("change", e => { mat = (e.target as HTMLSelectElement).value; if (gcode) simulate(true); });

  $("c3d-run").onclick = compute;
  $("c3d-stop").onclick = () => cancelPaths3d();
  $("c3d-load").onclick = () => {
    if (gcode && loadGcodeFromText(gcode, t("c3d.jobName", { name }), log)) log(t("c3d.loaded", { n: gcode.split("\n").length }));
  };
  $("c3d-save").onclick = async () => {
    if (!gcode) return;
    // Post-Prozessor: nur die Datei. GRBL in mm speichert genau den gezeigten G-Code
    const text = await postedText(regen ? withPost(regen) : gcode, log);
    if (text === null) return;
    try {
      const filePath = await save({
        title: t("rp.saveGcode"),
        defaultPath: postFileName(name.replace(/\.[^.]+$/, "") + "-3d.gcode"),
        filters: [{ name: t("stream.dlgFilter"), extensions: postExtensions() }]
      });
      if (filePath) {
        await writeFile(filePath, new TextEncoder().encode(text));
        log(t("gcw.saved", { p: filePath }));
      }
    } catch (err) {
      log(t("gcw.saveError", { e: String(err) }));
    }
  };
  const close = () => {
    closed = true;
    if (running) cancelPaths3d();
    viewer.destroy();
    ov.remove();
  };
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $("c3d-close").onclick = close;
}
