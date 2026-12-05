/**
 * RELIEF-DIALOG (Fräse): aus einem Bild oder aus geschlossenen Konturen eine Reliefoberfläche machen.
 * Links die Werte, rechts die 3D-Ansicht (rechnet bei jeder Änderung auf einem kleinen Raster neu).
 * „Weiter“ rechnet das volle Raster im Hintergrund und öffnet den normalen 3D-Fräsen-Dialog (cam3dDialog.ts):
 * Schruppen, Schlichten, Simulation, Einrichteblatt und Warnungen sind dieselben wie bei einem STL-Modell.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { state } from "../main";
import { isMill } from "../machineMode";
import { isClosedShape, shapeToPaths, MM_TO_PIXEL } from "../shapeTransform";
import { loadImage, toGray } from "../importers/imageTrace";
import { Viewer3D, Mesh } from "../view3d/viewer3d";
import { lookOn } from "../view3d/look";
import { MATERIALS, materialView } from "../materialView";
import { openCam3D } from "./cam3dDialog";
import { HeightField, fieldPreviewTris, fieldRange, gridFor } from "../relief/heightField.ts";
import { grayToField, resampleGray, DEFAULT_IMAGE_RELIEF } from "../relief/imageRelief.ts";
import { VPt, loopBounds, loopsToField, ReliefProfile } from "../relief/vectorRelief.ts";
import { ReliefBuilt, ReliefJob, buildRelief } from "../relief/reliefBuild.ts";
import { reliefBody, reliefFromRaw } from "../relief/reliefRust.ts";
import { importInApp } from "../importers/importRust";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_relief";
const PREVIEW_CELLS = 240;
const DETAIL: Record<string, number> = { low: 300, mid: 600, high: 1000 };

interface Vals {
  w: number; h: number; keep: boolean; depth: number; base: number; invert: boolean; smooth: number; contrast: number; gamma: number;
  border: number; fade: number; fadeTo: "top" | "bottom"; detail: string;
  vHeight: number; vProfile: ReliefProfile; vWidth: number; vPad: number; vSmooth: number;
}

const defaults = (): Vals => ({
  w: 100, h: 100, keep: true, ...DEFAULT_IMAGE_RELIEF, base: 3, detail: "mid",
  vHeight: 4, vProfile: "round", vWidth: 1.5, vPad: 4, vSmooth: 0
});

function loadVals(): Vals {
  const o = defaults();
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    for (const k of Object.keys(o) as (keyof Vals)[]) if (typeof s[k] === typeof o[k]) (o as any)[k] = s[k];
  } catch { /* Standard */ }
  if (!(o.detail in DETAIL)) o.detail = "mid";
  if (!["round", "slope", "dome"].includes(o.vProfile)) o.vProfile = "round";
  if (o.fadeTo !== "bottom") o.fadeTo = "top";
  return o;
}

/** Volles Raster ohne die App: dieselbe Rust-Datei als WebAssembly (sofort) */
function runFull(job: ReliefJob, _onWorker: (w: Worker) => void): Promise<ReliefBuilt | null> {
  return Promise.resolve().then(() => buildRelief(job));
}

/**
 * Dreiecke → Anzeige; die Oberfläche (die ersten top Werte) bekommt weiche Normalen aus dem Feld.
 * Schalter „Rust“: Material wie die Simulation (look.ts) – Oberfläche nach Höhe (Kernfarbe, wo tiefer als die Oberkante),
 * Seitenwände als Schnittfläche; sonst einfarbig wie bisher
 */
function viewMesh(tris: Float32Array, f: HeightField, topLen: number, lift: number): Mesh[] {
  const dx = f.w / (f.nx - 1), dy = f.h / (f.ny - 1);
  const pos = new Array<number>(tris.length), nrm = new Array<number>(tris.length);
  const Z = (i: number, j: number) => f.z[Math.max(0, Math.min(f.ny - 1, j)) * f.nx + Math.max(0, Math.min(f.nx - 1, i))];
  for (let k = 0; k < tris.length; k += 9) {
    let flat: number[] | null = null;
    for (let c = 0; c < 9; c += 3) {
      const x = tris[k + c], y = tris[k + c + 1], z = tris[k + c + 2];
      pos[k + c] = x; pos[k + c + 1] = y; pos[k + c + 2] = z + lift;
      let n: number[];
      if (k < topLen) {
        const i = Math.round(x / dx), j = Math.round(y / dy);
        n = [-(Z(i + 1, j) - Z(i - 1, j)) / (2 * dx), -(Z(i, j + 1) - Z(i, j - 1)) / (2 * dy), 1];
      } else {
        if (!flat) {
          const u = [tris[k + 3] - tris[k], tris[k + 4] - tris[k + 1], tris[k + 5] - tris[k + 2]], v = [tris[k + 6] - tris[k], tris[k + 7] - tris[k + 1], tris[k + 8] - tris[k + 2]];
          flat = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        }
        n = flat;
      }
      const l = Math.hypot(n[0], n[1], n[2]) || 1;
      nrm[k + c] = n[0] / l; nrm[k + c + 1] = n[1] / l; nrm[k + c + 2] = n[2] / l;
    }
  }
  const color: [number, number, number] = [0.78, 0.62, 0.42];
  if (!lookOn()) return [{ pos, nrm, color }];
  // wie das Fenster „3D-Fräsen“: Material der Materialansicht, sonst Birke
  const mat = materialView() || MATERIALS.find(m => m.id === "birch") || MATERIALS[0];
  return [
    { pos: pos.slice(0, topLen), nrm: nrm.slice(0, topLen), color, look: { mat, kind: 0, top: lift, deep: lift } },
    { pos: pos.slice(topLen), nrm: nrm.slice(topLen), color, look: { mat, kind: 1, top: lift } }
  ];
}

interface Source {
  /** Formular im Rust-Fenster */
  kind: "image" | "vector";
  title: string;
  name: string;
  hint: string;
  form: (num: (id: string, label: string, unit?: string, step?: string, tip?: string) => string) => string;
  /** kleines Raster für die Ansicht */
  preview: (o: Vals) => { field: HeightField; flat: boolean } | null;
  full: (o: Vals) => ReliefJob;
  /** Felder: id → Wert */
  fields: [string, keyof Vals, number, number][];
  info: (o: Vals) => { w: number; h: number };
  aspect?: number;
}

type Fill = { vals: Record<string, string>; checks: Record<string, boolean>; sels: Record<string, string> };
/** Was das Fenster anzeigt – im bisherigen Fenster das DOM, im Rust-Fenster eine Meldung an Rust */
type ROut = {
  fill(f: Fill): void;
  set(id: string, v: string): void;
  size(text: string): void;
  warn(show: boolean, text: string): void;
  next(off: boolean, text: string): void;
  canvas(): HTMLCanvasElement | null;
  remove(): void;
};
const CHECKS: [string, keyof Vals][] = [["rlf-keep", "keep"], ["rlf-invert", "invert"]];
const SELECTS: [string, keyof Vals][] = [["rlf-fadeto", "fadeTo"], ["rlf-profile", "vProfile"], ["rlf-detail", "detail"]];

/** Werte, Vorschau und „Weiter“ – für beide Fenster gleich */
function reliefCtl(src: Source, log: (s: string) => void, out: ROut) {
  const o = loadVals();
  if (src.aspect) { o.h = +(o.w / src.aspect).toFixed(2); }
  let viewer: Viewer3D | null = null;
  let worker: Worker | null = null, closed = false, first = true, timer = 0, flatNow = false;

  const fill = () => out.fill({
    vals: Object.fromEntries(src.fields.map(([id, k]) => [id, String(o[k])])),
    checks: Object.fromEntries(CHECKS.map(([id, k]) => [id, !!o[k]])),
    sels: Object.fromEntries(SELECTS.map(([id, k]) => [id, String(o[k])])),
  });
  const draw = () => {
    if (closed) return;
    const p = src.preview(o);
    if (!p) return;
    flatNow = p.flat;
    const range = fieldRange(p.field), thick = range + o.base;
    const tris = fieldPreviewTris(p.field, -thick);
    viewer?.setMeshes(viewMesh(tris, p.field, (p.field.nx - 1) * (p.field.ny - 1) * 18, thick), !first);
    first = false;
    const s = src.info(o), g = gridFor(s.w, s.h, DETAIL[o.detail]);
    out.size(t("rlf.sizeInfo", { w: s.w.toFixed(1), h: s.h.toFixed(1), d: range.toFixed(2), t: thick.toFixed(2), nx: g.nx, ny: g.ny }));
    out.warn(flatNow, flatNow ? t("rlf.flat") : "");
  };
  const later = () => {
    try { localStorage.setItem(KEY, JSON.stringify(o)); } catch { /* egal */ }
    clearTimeout(timer);
    timer = window.setTimeout(draw, 60);
  };
  const close = () => {
    closed = true;
    clearTimeout(timer);
    worker?.terminate();
    viewer?.destroy();
    out.remove();
  };
  return {
    start() {
      const cv = out.canvas();
      if (cv) viewer = new Viewer3D(cv);
      fill();
      draw();
    },
    /** Eingabe in ein Zahlenfeld */
    num(id: string, value: string) {
      const f = src.fields.find(x => x[0] === id);
      if (!f) return;
      const [, k, lo, hi] = f, v = parseFloat(value);
      if (!Number.isFinite(v) || v < lo || v > hi) return;     // beim Tippen nichts verwerfen; beim Verlassen zurücksetzen
      const old = o[k] as number;
      (o as any)[k] = v;
      if (o.keep && src.aspect && (k === "w" || k === "h")) {
        if (k === "w") { o.h = +(v / src.aspect).toFixed(2); out.set("rlf-h", String(o.h)); }
        else { o.w = +(v * src.aspect).toFixed(2); out.set("rlf-w", String(o.w)); }
      }
      if (old !== v) later();
    },
    /** Zahlenfeld verlassen: alle Felder zeigen wieder die gültigen Werte */
    changed: fill,
    check(id: string, on: boolean) {
      const c = CHECKS.find(x => x[0] === id);
      if (!c) return;
      (o as any)[c[1]] = on;
      if (c[1] === "keep" && o.keep && src.aspect) { o.h = +(o.w / src.aspect).toFixed(2); fill(); }
      later();
    },
    select(id: string, v: string) {
      const c = SELECTS.find(x => x[0] === id);
      if (!c) return;
      (o as any)[c[1]] = v;
      later();
    },
    close,
    async next() {
      if (flatNow) { out.warn(true, t("rlf.flat")); return; }
      out.next(true, t("rlf.building"));
      try {
        // in the app Rust builds the relief (relief.rs, relief_build), without Rust (or if it fails) the worker does
        const job = src.full(o);
        let r: ReliefBuilt | null | undefined;
        if (importInApp()) {
          try {
            const { invoke } = await import("@tauri-apps/api/core");
            r = reliefFromRaw(await invoke<ArrayBuffer>("relief_build", reliefBody(job)));
          } catch (e) { console.warn("relief_build failed in Rust, the window builds the relief:", e); r = undefined; }
        }
        if (r === undefined) r = await runFull(job, w => { worker = w; });
        if (closed || !r) return;
        const p = src.preview(o);
        const thick = fieldRange(r.field) + o.base;
        const preview = fieldPreviewTris(p ? p.field : r.field, -thick);
        const place = src.full(o).kind === "vector" ? { x0: +r.x0.toFixed(2), y0: +r.y0.toFixed(2) } : {};
        close();
        openCam3D(src.name, r.pos, log, { ...place, thick: +thick.toFixed(2), preview, field: r.field });
      } catch (e) {
        if (closed) return;
        out.next(false, "▶ " + t("rlf.next"));
        out.warn(true, t("rlf.error", { e: String((e as any)?.message ?? e) }));
      }
    },
  };
}

function openDialog(src: Source, log: (s: string) => void) {
  if (options.rust2d) {
    void loadRustUi().then(ui => (ui?.open_relief && options.rust2d ? openDialogRust(ui, src, log) : openDialogTs(src, log)));
    return;
  }
  openDialogTs(src, log);
}

/** Rust-Fenster (Schalter „Rust“): Rust zeichnet das Formular, Vorschau und Rechnen bleiben hier */
function openDialogRust(ui: any, src: Source, log: (s: string) => void) {
  document.getElementById("rlf-overlay")?.remove();
  let cb: ((json: string) => void) | null = null;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  const ctl = reliefCtl(src, log, {
    fill: f => tell({ fill: f }),
    set: (id, v) => tell({ set: { id, v } }),
    size: text => tell({ size: text }),
    warn: (show, text) => tell({ warn: { show, text } }),
    next: (off, text) => tell({ next: { off, text } }),
    canvas: () => document.querySelector<HTMLCanvasElement>("#rlf-overlay #rlf-cv"),
    remove: () => ui.close_relief(),
  });
  const texts = Object.fromEntries([...keysWithPrefix("rlf."), "dlg.close"].map(k => [k, t(k)]));
  ui.open_relief(JSON.stringify(texts), JSON.stringify({ kind: src.kind, title: src.title, name: src.name, hint: src.hint }), {
    bind: (f: (json: string) => void) => { cb = f; },
    start: ctl.start, num: ctl.num, changed: ctl.changed, check: ctl.check, select: ctl.select, close: ctl.close,
    next: () => void ctl.next(),
  });
}

function openDialogTs(src: Source, log: (s: string) => void) {
  document.getElementById("rlf-overlay")?.remove();
  const num = (id: string, label: string, unit = "mm", step = "0.1", tip = "") =>
    `<div class="dlg-row"${tip ? ` data-tip="${tip.replace(/"/g, "&quot;")}"` : ""}><span>${label}</span><span class="dlg-num"><input id="${id}" type="number" step="${step}" class="prop-input"><em>${unit}</em></span></div>`;
  const ov = document.createElement("div");
  ov.id = "rlf-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:min(1000px, calc(100vw - 32px));">
      <h3>🏔 ${t(src.title)} <span class="dlg-hint" id="rlf-name" style="font-weight:400;"></span></h3>
      <div class="c3d-grid">
        <div class="c3d-form">
          ${src.hint ? `<div class="mat-beta">${t(src.hint)}</div>` : ""}
          ${src.form(num)}
          <div class="dlg-row"><span>${t("rlf.detail")}</span><select id="rlf-detail" class="prop-input" style="width:auto;">
            <option value="low">${t("rlf.detail.low")}</option><option value="mid">${t("rlf.detail.mid")}</option><option value="high">${t("rlf.detail.high")}</option></select></div>
          <div class="dlg-hint" id="rlf-size"></div>
        </div>
        <div class="c3d-view">
          <canvas id="rlf-cv"></canvas>
          <div id="rlf-warn" class="mat-beta" style="display:none;"></div>
        </div>
      </div>
      <div class="dlg-buttons">
        <button id="rlf-next" class="btn-primary">▶ ${t("rlf.next")}</button>
        <button id="rlf-close" class="btn-secondary" style="margin-left:auto;">${t("dlg.close")}</button>
      </div>
    </div>`;
  (ov.querySelector("#rlf-name") as HTMLElement).textContent = src.name;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as E;
  const warn = $<HTMLElement>("rlf-warn");
  const ctl = reliefCtl(src, log, {
    fill: f => {
      for (const [id, v] of Object.entries(f.vals)) { const e = $(id); if (e) e.value = v; }
      for (const [id, on] of Object.entries(f.checks)) { const e = $(id); if (e) e.checked = on; }
      for (const [id, v] of Object.entries(f.sels)) { const e = $<HTMLSelectElement>(id); if (e) e.value = v; }
    },
    set: (id, v) => { $(id).value = v; },
    size: text => { $<HTMLElement>("rlf-size").textContent = text; },
    warn: (show, text) => { warn.style.display = show ? "" : "none"; warn.textContent = text; },
    next: (off, text) => { const btn = $<HTMLButtonElement>("rlf-next"); btn.disabled = off; btn.textContent = text; },
    canvas: () => $<HTMLCanvasElement>("rlf-cv"),
    remove: () => ov.remove(),
  });
  for (const [id] of src.fields) $(id)?.addEventListener("input", () => ctl.num(id, $(id).value));
  for (const [id] of src.fields) $(id)?.addEventListener("change", ctl.changed);
  for (const [id] of CHECKS) $(id)?.addEventListener("change", () => ctl.check(id, $(id).checked));
  for (const [id] of SELECTS) $(id)?.addEventListener("change", () => ctl.select(id, $<HTMLSelectElement>(id).value));
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") ctl.close(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) ctl.close(); });
  $("rlf-close").onclick = ctl.close;
  $("rlf-next").onclick = () => void ctl.next();
  ctl.start();
}

/** Bild als Relief (aus dem Import) */
export async function openReliefFromImage(name: string, bytes: Uint8Array, log: (s: string) => void) {
  const img = await loadImage(name, bytes);
  const { gray: raw, W, H } = toGray(img);
  const gray = new Float32Array(W * H);
  for (let i = 0; i < gray.length; i++) gray[i] = raw[i] / 255;
  // kleine Kopie für die Ansicht: bleibt flüssig, auch bei großen Fotos
  const k = Math.min(1, 480 / Math.max(W, H));
  const pw = Math.max(2, Math.round(W * k)), ph = Math.max(2, Math.round(H * k));
  const small = resampleGray(gray, W, H, pw, ph);
  const jobOpts = (o: Vals, long: number) => {
    const { nx, ny } = gridFor(o.w, o.h, long);
    return { w: o.w, h: o.h, nx, ny, depth: o.depth, invert: o.invert, smooth: o.smooth, contrast: o.contrast, gamma: o.gamma, border: o.border, fade: o.fade, fadeTo: o.fadeTo };
  };
  openDialog({
    kind: "image", title: "rlf.titleImage", name, hint: "rlf.honest", aspect: W / H,
    form: num => `
      <div class="c3d-sec">${t("rlf.secSize")}</div>
      ${num("rlf-w", t("rlf.width"))}${num("rlf-h", t("rlf.height"))}
      <label class="eng-ck"><input type="checkbox" id="rlf-keep"> ${t("rlf.keep")}</label>
      <div class="c3d-sec">${t("rlf.secHeight")}</div>
      ${num("rlf-depth", t("rlf.depth"))}${num("rlf-base", t("rlf.base"), "mm", "0.5", t("rlf.baseTip"))}
      <label class="eng-ck"><input type="checkbox" id="rlf-invert"> ${t("rlf.invert")}</label>
      ${num("rlf-smooth", t("rlf.smooth"), "mm", "0.1", t("rlf.smoothTip"))}
      ${num("rlf-contrast", t("rlf.contrast"), "", "0.1")}${num("rlf-gamma", t("rlf.gamma"), "", "0.1", t("rlf.gammaTip"))}
      <div class="c3d-sec">${t("rlf.secEdge")}</div>
      ${num("rlf-border", t("rlf.border"), "mm", "0.5", t("rlf.borderTip"))}${num("rlf-fade", t("rlf.fade"), "mm", "0.5", t("rlf.fadeTip"))}
      <div class="dlg-row"><span>${t("rlf.fadeTo")}</span><select id="rlf-fadeto" class="prop-input" style="width:auto;">
        <option value="top">${t("rlf.fadeTo.top")}</option><option value="bottom">${t("rlf.fadeTo.bottom")}</option></select></div>`,
    fields: [["rlf-w", "w", 1, 5000], ["rlf-h", "h", 1, 5000], ["rlf-depth", "depth", 0.01, 200], ["rlf-base", "base", 0, 500], ["rlf-smooth", "smooth", 0, 50],
      ["rlf-contrast", "contrast", 0.2, 5], ["rlf-gamma", "gamma", 0.2, 5], ["rlf-border", "border", 0, 500], ["rlf-fade", "fade", 0, 500]],
    preview: o => grayToField(small, pw, ph, jobOpts(o, PREVIEW_CELLS)),
    full: o => ({ kind: "image", gray, sw: W, sh: H, opts: jobOpts(o, DETAIL[o.detail]) }),
    info: o => ({ w: o.w, h: o.h })
  }, log);
}

/** Ausgewählte geschlossene Formen als erhabenes Relief */
export function openReliefFromSelection(log: (s: string) => void) {
  if (!isMill()) { log(t("rlf.onlyMill")); return; }
  const ids = new Set(state.selectedShapeIds);
  const loops: VPt[][] = [];
  let open = 0;
  for (const s of state.shapes as any[]) {
    if (!ids.has(s.id)) continue;
    if (!isClosedShape(s)) { if (s.type !== "image") open++; continue; }
    for (const p of shapeToPaths(s)) loops.push(p.pts.map(q => ({ x: q.x / MM_TO_PIXEL, y: q.y / MM_TO_PIXEL })));
  }
  if (!loops.length) { log(t("rlf.noClosed")); return; }
  if (open) log(t("rlf.openSkipped", { n: open }));
  const b = loopBounds(loops);
  const opts = (o: Vals, long: number) => ({ height: o.vHeight, profile: o.vProfile, width: o.vWidth, pad: o.vPad, smooth: o.vSmooth, long });
  openDialog({
    kind: "vector", title: "rlf.titleVector", name: t("rlf.vectorName"), hint: "",
    form: num => `
      <div class="dlg-hint">${t("rlf.vectorHint")}</div>
      ${num("rlf-vheight", t("rlf.vHeight"))}${num("rlf-base", t("rlf.base"), "mm", "0.5", t("rlf.baseTip"))}
      <div class="dlg-row"><span>${t("rlf.profile")}</span><select id="rlf-profile" class="prop-input" style="width:auto;">
        <option value="round">${t("rlf.profile.round")}</option><option value="slope">${t("rlf.profile.slope")}</option><option value="dome">${t("rlf.profile.dome")}</option></select></div>
      ${num("rlf-vwidth", t("rlf.vWidth"), "mm", "0.1", t("rlf.vWidthTip"))}
      ${num("rlf-vsmooth", t("rlf.smooth"), "mm", "0.1", t("rlf.vSmoothTip"))}
      ${num("rlf-vpad", t("rlf.vPad"), "mm", "0.5", t("rlf.vPadTip"))}`,
    fields: [["rlf-vheight", "vHeight", 0.01, 200], ["rlf-base", "base", 0, 500], ["rlf-vwidth", "vWidth", 0, 500], ["rlf-vsmooth", "vSmooth", 0, 50], ["rlf-vpad", "vPad", 0, 500]],
    preview: o => loopsToField(loops, opts(o, PREVIEW_CELLS)),
    full: o => ({ kind: "vector", loops, opts: opts(o, DETAIL[o.detail]) }),
    info: o => ({ w: b.x1 - b.x0 + 2 * o.vPad, h: b.y1 - b.y0 + 2 * o.vPad })
  }, log);
}
