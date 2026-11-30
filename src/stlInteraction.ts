/**
 * 3D-IMPORT-DIALOG (STL, 3MF, OBJ, STEP): Datei laden -> Ansicht und Schnitthöhe wählen -> als 2D-Konturen einfügen.
 *
 * Farben in der Vorschau:  Blau = Außenkontur, Gelb = Loch, Rot = offene Linie (Modell undicht)
 */
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import {
  parseStl, weldMesh, viewCoords, sliceMesh, findBestHeight, stlBody, meshBody, meshSummary,
  StlView, StlMesh, WeldedMesh, ViewCoords, SliceResult
} from "./stlLoader";
import { checkImport, importInApp, readInRust } from "./importers/importRust";
import { Mesh3DPreview, render2D } from "./stlPreview";
import { createPolyline, MM_TO_PIXEL, newId } from "./shapeTransform";
import { applyPt, type Mat } from "./linkedCopies";
import { stampImport, type MeshCut } from "./reimportMatch";
import { updateDimensionInputs } from "./uiInputs";
import { assignPartGroups } from "./editor/parts";
import { checkedPartGroups } from "./editor/editMathRust";
import { parse3mf, parseObj, parseStep, MODEL_EXTENSIONS } from "./importers/meshImport";
import { t } from "./i18n/i18n";
import { recognizeFeatures, FeatureResult } from "./meshFeatures";
import { openCam3D } from "./ui/cam3dDialog";
import { isMill } from "./machineMode";
import { fmtLen, fmtLenShort, unitName } from "./units";

export function setupStlLoader(
  btn: HTMLElement | null,
  state: any,
  redraw: () => void,
  appendToConsole: (t: string) => void
) {
  if (!btn) return;

  btn.addEventListener("click", async () => {
    try {
      const selectedFile = await open({
        multiple: false,
        directory: false,
        title: t("stl.dlgTitle"),
        filters: [{ name: t("stl.dlgFilter"), extensions: [...MODEL_EXTENSIONS, ...MODEL_EXTENSIONS.map(e => e.toUpperCase())] }]
      });
      if (!selectedFile) return;

      const filePath = typeof selectedFile === "object" && selectedFile !== null
        ? (selectedFile as any).path
        : selectedFile;
      const fileName = String(filePath).split(/[\\/]/).pop() || "Modell";
      const binary = await readFile(filePath);
      await openStlFromBytes(fileName, binary, state, redraw, appendToConsole);
    } catch (err) {
      appendToConsole(t("stl.loadError", { e: String(err) }));
    }
  });
}

/** „Zeichnung neu einlesen“: Konturen nicht einfügen, sondern (in Modell-Koordinaten) übergeben; start = Einstellungen vom letzten Mal */
export interface ReimportTarget { start: MeshCut | null; take: (shapes: any[]) => void }

/** 3D-Modell (STL, 3MF, OBJ, STEP) aus bereits gelesenen Bytes öffnen (wird auch vom allgemeinen Import benutzt) */
export async function openStlFromBytes(
  fileName: string,
  binary: Uint8Array,
  state: any,
  redraw: () => void,
  appendToConsole: (t: string) => void,
  re?: ReimportTarget
) {
  appendToConsole(t("stl.reading", { name: fileName }));
  const ext = (fileName.split(".").pop() || "").toLowerCase();
  let mesh;
  if (ext === "3mf") mesh = await parse3mf(binary);
  else if (ext === "obj") { mesh = parseObj(binary); appendToConsole(t("m3d.objUnits")); }
  else if (ext === "step" || ext === "stp") {
    appendToConsole(t("m3d.stepWait"));
    const t0 = performance.now();
    mesh = await parseStep(binary);
    appendToConsole(t("m3d.stepDone", { s: ((performance.now() - t0) / 1000).toFixed(1) }));
  } else {
    const buffer = binary.buffer.slice(binary.byteOffset, binary.byteOffset + binary.byteLength) as ArrayBuffer;
    mesh = parseStl(buffer);
  }
  // 3MF/OBJ: Rust liest dieselbe Datei im Hintergrund und vergleicht Anzahl, Größe und Prüfsumme der Dreiecke
  if ((ext === "3mf" || ext === "obj") && importInApp()) checkImport("import_mesh", meshBody(ext, binary), meshSummary(mesh));
  const welded = weldMesh(mesh);
  const size = mesh.max.map((m, i) => (m - mesh.min[i]).toFixed(1));
  appendToConsole(
    t("stl.loaded", { n: mesh.triangleCount, fmt: mesh.format === "ascii" ? t("stl.ascii") : mesh.format === "binary" ? t("stl.binary") : mesh.format.toUpperCase(), x: size[0], y: size[1], z: size[2] })
  );
  // Vergleich mit Rust beim Einfügen: STL-Datei selbst, sonst die Dreiecksliste (nur mit endlichen Zahlen)
  const rust: RustSource | undefined = !importInApp() || !mesh.positions.every(Number.isFinite) ? undefined
    : mesh.format === "binary" || mesh.format === "ascii" ? { mesh, source: "stl", data: binary }
    : { mesh, source: "positions", data: mesh.positions };
  showStlDialog(fileName, welded, size, state, redraw, appendToConsole, re, rust);
}

/** Woraus Rust (stlslice.rs) das Modell nachrechnet */
interface RustSource { mesh: StlMesh; source: "stl" | "positions"; data: Uint8Array | Float32Array }

const VIEW_LABELS = (v: StlView) => t(`stl.view.${v}`);
const VIEWS: StlView[] = ["top", "front", "left", "bottom", "back", "right"];

function showStlDialog(
  fileName: string,
  mesh: WeldedMesh,
  size: string[],
  state: any,
  redraw: () => void,
  appendToConsole: (t: string) => void,
  re?: ReimportTarget,
  rust?: RustSource
) {
  document.getElementById("stl-dialog-overlay")?.remove();

  const overlay = document.createElement("div");
  overlay.id = "stl-dialog-overlay";
  overlay.innerHTML = `
    <div class="stl-dlg">
      <div class="stl-dlg-head">
        <h3>📐 ${t("stl.title")}</h3>
        <span class="stl-dlg-file">${escapeHtml(fileName)} · ${[0, 1, 2].map(i => fmtLenShort(Number(size[i]), 2)).join(" × ")} ${unitName()}</span>
      </div>

      <div class="stl-dlg-cols">
        <div class="stl-dlg-col">
          <div class="stl-dlg-label">${t("stl.step1")}</div>
          <canvas id="stl-3d" width="330" height="250"></canvas>
          <div class="stl-dlg-views">
            ${VIEWS.map(v =>
              `<button class="stl-view-btn${v === "top" ? " active" : ""}" data-view="${v}">${VIEW_LABELS(v)}</button>`
            ).join("")}
          </div>
        </div>

        <div class="stl-dlg-col">
          <div class="stl-dlg-label">${t("stl.step2")}</div>
          <canvas id="stl-2d" width="330" height="250"></canvas>
          <div id="stl-info" class="stl-dlg-info"></div>
        </div>
      </div>

      <div class="stl-dlg-label" style="margin-top:12px;">${t("stl.step3")}</div>
      <div class="stl-dlg-row">
        <input type="range" id="stl-height" min="0" max="1000" step="1" value="500" style="flex:1;">
        <span id="stl-height-val" class="stl-dlg-mono">–</span>
      </div>
      <div class="stl-dlg-row">
        <button class="stl-small-btn" data-h="auto" data-tip="${t("stl.autoTip")}">✨ ${t("stl.auto")}</button>
        <button class="stl-small-btn" data-h="0.02">${t("stl.hBottom")}</button>
        <button class="stl-small-btn" data-h="0.5">${t("stl.hMiddle")}</button>
        <button class="stl-small-btn" data-h="0.98">${t("stl.hTop")}</button>
        <span style="flex:1"></span>
        <label class="stl-dlg-mono">${t("stl.scale")} <input type="number" id="stl-scale" value="100" min="1" step="1" style="width:64px;"> %</label>
      </div>
      <label class="stl-dlg-check"><input type="checkbox" id="stl-holes" checked> ${t("stl.holes")}</label>
      <label class="stl-dlg-check" data-tip="${escapeHtml(t("stl.autoFeatTip"))}"><input type="checkbox" id="stl-feat"> 🧩 ${t("stl.autoFeat")}</label>

      <div id="stl-warning" class="stl-dlg-warn" style="display:none;"></div>

      <div class="stl-dlg-row" style="margin-top:14px;">
        <button id="stl-cancel" class="stl-btn-cancel">${t("dlg.cancel")}</button>
        ${re || !isMill() ? "" : `<button id="stl-cam3d" class="stl-btn-cancel" data-tip="${escapeHtml(t("c3d.openTip"))}">🏔 ${t("c3d.open")}</button>`}
        <button id="stl-insert" class="stl-btn-ok">✔ ${t(re ? "reimp.compare" : "stl.insert")}</button>
      </div>
    </div>

    <style>
      #stl-dialog-overlay { position: fixed; inset: 0; z-index: 5000; background: rgba(0,0,0,0.75);
        display: flex; align-items: center; justify-content: center; font-family: var(--font-ui, sans-serif); }
      .stl-dlg { background: var(--bg-panel, #1f1f26); border: 1px solid var(--border-color, #35353f);
        border-radius: 12px; padding: 18px; width: 720px; max-width: 96vw; max-height: 96vh; overflow: auto;
        color: var(--text-main, #e6e6ee); box-shadow: 0 20px 60px rgba(0,0,0,0.7); }
      .stl-dlg-head { display: flex; align-items: baseline; gap: 12px; flex-wrap: wrap; margin-bottom: 12px; }
      .stl-dlg-head h3 { margin: 0; font-size: 1.1rem; }
      .stl-dlg-file { font-family: monospace; font-size: 0.78rem; color: var(--text-muted, #9a9aae); }
      .stl-dlg-cols { display: flex; gap: 14px; flex-wrap: wrap; }
      .stl-dlg-col { flex: 1; min-width: 300px; display: flex; flex-direction: column; gap: 6px; }
      .stl-dlg-col canvas { width: 100%; height: auto; border: 1px solid var(--border-color, #35353f); border-radius: 8px; background: #121216; }
      .stl-dlg-label { font-size: 0.8rem; font-weight: 700; color: var(--text-muted, #9a9aae); }
      .stl-dlg-views { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; }
      .stl-view-btn, .stl-small-btn { padding: 7px 4px; border-radius: 6px; background: var(--bg-panel-2, #26262f);
        border: 1px solid var(--border-color, #35353f); color: var(--text-main, #e6e6ee); font-size: 0.8rem; font-weight: 600; cursor: pointer; }
      .stl-small-btn { padding: 5px 10px; }
      .stl-view-btn:hover, .stl-small-btn:hover { border-color: var(--accent-color, #6d4aff); }
      .stl-view-btn.active { background: var(--accent-color, #6d4aff); border-color: var(--accent-color, #6d4aff); color: #fff; }
      .stl-dlg-row { display: flex; align-items: center; gap: 8px; margin-top: 6px; flex-wrap: wrap; }
      .stl-dlg-mono { font-family: monospace; font-size: 0.8rem; color: var(--text-main, #e6e6ee); }
      .stl-dlg-info { font-size: 0.8rem; line-height: 1.5; }
      .stl-dlg-check { display: flex; gap: 6px; align-items: center; font-size: 0.8rem; margin-top: 8px; }
      .stl-dlg-warn { margin-top: 10px; padding: 8px 10px; border-radius: 6px; font-size: 0.8rem;
        background: rgba(255, 77, 77, 0.12); border: 1px solid rgba(255, 77, 77, 0.5); color: var(--lt-red, #ffb3b3); }
      .stl-btn-cancel { flex: 1; padding: 9px; border-radius: 6px; border: 1px solid var(--border-color, #35353f);
        background: transparent; color: var(--text-muted, #9a9aae); cursor: pointer; }
      .stl-btn-ok { flex: 2; padding: 9px; border-radius: 6px; border: none; font-weight: 700; cursor: pointer;
        background: var(--accent-color, #6d4aff); color: #fff; }
      .stl-btn-ok:disabled { opacity: 0.4; cursor: not-allowed; }
    </style>
  `;
  document.body.appendChild(overlay);

  const $ = <T extends HTMLElement>(sel: string) => overlay.querySelector(sel) as T;
  const canvas3d = $<HTMLCanvasElement>("#stl-3d");
  const canvas2d = $<HTMLCanvasElement>("#stl-2d");
  const slider = $<HTMLInputElement>("#stl-height");
  const heightVal = $<HTMLSpanElement>("#stl-height-val");
  const scaleInput = $<HTMLInputElement>("#stl-scale");
  const holesCheck = $<HTMLInputElement>("#stl-holes");
  const info = $<HTMLDivElement>("#stl-info");
  const warning = $<HTMLDivElement>("#stl-warning");
  const insertBtn = $<HTMLButtonElement>("#stl-insert");
  const featCheck = $<HTMLInputElement>("#stl-feat");
  // Zerlegen dauert etwas – nur einmal je Ansicht rechnen
  let feat: FeatureResult | null = null, featView: StlView | null = null;
  const features = () => {
    if (!feat || featView !== view) { feat = recognizeFeatures(mesh, vc); featView = view; }
    return feat;
  };

  const preview3d = new Mesh3DPreview(canvas3d, mesh);
  let view: StlView = "top";
  let vc: ViewCoords = viewCoords(mesh, view);
  let slice: SliceResult | null = null;
  let pending = false;

  const heightFromSlider = () => vc.minW + (vc.maxW - vc.minW) * (parseInt(slider.value) / 1000);
  const setSliderToHeight = (h: number) => {
    const span = vc.maxW - vc.minW;
    slider.value = String(span > 0 ? Math.round(((h - vc.minW) / span) * 1000) : 500);
  };

  const update = () => {
    pending = false;
    if (featCheck.checked) return updateFeatures();
    const h = heightFromSlider();
    slice = sliceMesh(mesh, vc, h);
    heightVal.textContent = t("stl.aboveBed", { v: (h - vc.minW).toFixed(2) });

    const shown = holesCheck.checked ? slice : { ...slice, loops: slice.loops.filter(l => !l.isHole) };
    const pct = parseFloat(scaleInput.value) || 100;
    preview3d.draw(slice);
    render2D(canvas2d, shown, pct);

    const f = pct / 100;
    info.innerHTML = slice.loops.length === 0
      ? t("stl.noContour")
      : `<b style="color:#3aa0ff">${slice.outerCount}</b> ${t("stl.outer")}, ` +
        `<b style="color:var(--lt-amber, #ffc107)">${slice.holeCount}</b> ${t("stl.holesCount")}` +
        (slice.openCount ? `, <b style="color:#ff4d4d">${slice.openCount}</b> ${t("stl.open")}` : "") +
        `<br>${t("stl.size")}: ${fmtLen((slice.maxU - slice.minU) * f, 2)} × ${fmtLen((slice.maxV - slice.minV) * f, 2)} ${unitName()}`;

    if (slice.openCount > 0) {
      warning.style.display = "block";
      warning.textContent =
        t("stl.openWarning", { n: slice.openCount });
    } else {
      warning.style.display = "none";
    }
    insertBtn.disabled = slice.loops.length === 0;
  };
  /** Ansicht „Automatisch zerlegen“: alle erkannten Formen zeigen, Höhe spielt keine Rolle */
  const updateFeatures = () => {
    const f = features();
    const pct = parseFloat(scaleInput.value) || 100, k = pct / 100;
    const shown: SliceResult = {
      height: vc.maxW, outerCount: 0, holeCount: 0, openCount: 0,
      minU: f.minU, maxU: f.maxU, minV: f.minV, maxV: f.maxV,
      loops: f.features.map(x => ({ points: x.points, closed: true, isHole: x.kind !== "outside", area: 0 }))
    };
    render2D(canvas2d, shown, pct);
    const n = (k2: string) => f.features.filter(x => x.kind === k2).length;
    const depths = [...new Set(f.features.filter(x => x.kind === "pocket").map(x => +(x.depth * k).toFixed(2)))].sort((a, b) => a - b);
    heightVal.textContent = "–";
    info.innerHTML = f.features.length
      ? t("stl.featInfo", { o: n("outside"), h: n("inside"), p: n("pocket"), t: (f.thickness * k).toFixed(2) })
        + (depths.length ? `<br>${t("stl.featDepths", { d: depths.join(" / ") })}` : "")
      : t("stl.noContour");
    const warn = [f.steps ? t("stl.featSteps", { n: f.steps }) : "", f.fromBelow ? t("stl.featBelow", { n: f.fromBelow }) : "",
      f.open ? t("stl.openWarning", { n: f.open }) : ""].filter(Boolean).join(" ");
    warning.style.display = warn ? "block" : "none";
    warning.textContent = warn;
    insertBtn.disabled = !f.features.length;
  };
  featCheck.addEventListener("change", () => { slider.disabled = holesCheck.disabled = featCheck.checked; update(); });

  const scheduleUpdate = () => {
    if (pending) return;
    pending = true;
    requestAnimationFrame(update);
  };

  let best = NaN; // automatische Höhe der aktuellen Ansicht (für den Vergleich mit Rust)
  const applyView = (v: StlView) => {
    view = v;
    vc = viewCoords(mesh, view);
    preview3d.setView(vc);
    best = findBestHeight(mesh, vc);
    setSliderToHeight(best);
    update();
  };

  overlay.querySelectorAll<HTMLButtonElement>(".stl-view-btn").forEach(b => {
    b.addEventListener("click", () => {
      overlay.querySelectorAll(".stl-view-btn").forEach(x => x.classList.remove("active"));
      b.classList.add("active");
      applyView(b.dataset.view as StlView);
    });
  });

  overlay.querySelectorAll<HTMLButtonElement>(".stl-small-btn").forEach(b => {
    b.addEventListener("click", () => {
      const h = b.dataset.h!;
      if (h === "auto") setSliderToHeight(findBestHeight(mesh, vc));
      else slider.value = String(Math.round(parseFloat(h) * 1000));
      update();
    });
  });

  slider.addEventListener("input", scheduleUpdate);
  scaleInput.addEventListener("input", scheduleUpdate);
  holesCheck.addEventListener("change", scheduleUpdate);

  const close = () => overlay.remove();
  $("#stl-cancel").addEventListener("click", close);
  overlay.addEventListener("mousedown", e => { if (e.target === overlay) close(); });

  // 3D-Fräsen: ganzes Modell in der gewählten Blickrichtung (w = Höhe) an den 3D-Dialog geben
  overlay.querySelector("#stl-cam3d")?.addEventListener("click", () => {
    const pos = new Float32Array(mesh.triangleCount * 9);
    for (let i = 0; i < mesh.triangleCount * 3; i++) {
      const id = mesh.tris[i];
      pos[i * 3] = vc.u[id]; pos[i * 3 + 1] = vc.v[id]; pos[i * 3 + 2] = vc.w[id];
    }
    close();
    openCam3D(fileName, pos, appendToConsole);
  });

  let inserting = false;
  insertBtn.addEventListener("click", async () => {
    if (inserting) return;
    if (featCheck.checked) {
      // in the app Rust recognises the features (stlslice.rs, recognize_features), without Rust the window does
      inserting = true;
      const f = rust ? await readInRust<ReturnType<typeof features>>("import_stl_features", stlBody(rust.source, rust.data, view, 0), () => features(),
        { usable: x => Array.isArray(x?.features) }).finally(() => { inserting = false; }) : features();
      if (!overlay.isConnected) return;
      if (!f.features.length) return;
      const pct = parseFloat(scaleInput.value) || 100;
      const cut: MeshCut = { v: view, h: 0, p: pct, holes: true, feat: true };
      if (re) { close(); re.take(featuresToShapes(f, pct / 100, fileName, "file", cut, true)); return; }
      const shapes = featuresToShapes(f, pct / 100, fileName, newId(), cut);
      state.shapes = [...state.shapes, ...shapes];
      state.selectedShapeIds = shapes.map((s: any) => s.id);
      const n = (k: string) => shapes.filter((s: any) => s.millingMode === k).length;
      appendToConsole(t("stl.featInserted", { o: n("outside"), h: n("inside"), p: n("pocket") }));
      close();
      updateDimensionInputs(null);
      redraw();
      return;
    }
    if (!slice || slice.loops.length === 0) return;
    // in the app the slice that is inserted comes from Rust (stlslice.rs, import_stl) at the same height; the live preview
    // while moving the height stays the window's
    let sl = slice;
    if (rust) {
      inserting = true;
      const at = slice;
      const r = await readInRust<{ slice: typeof at }>("import_stl", stlBody(rust.source, rust.data, view, at.height), () => ({ slice: at }),
        { usable: x => !!x?.slice && Array.isArray(x.slice.loops) && Number.isFinite(x.slice.height) }).finally(() => { inserting = false; });
      if (!overlay.isConnected) return;
      sl = r.slice;
      if (sl.loops.length === 0) return;
    }
    const pct = parseFloat(scaleInput.value) || 100;
    const cut: MeshCut = { v: view, h: sl.height - vc.minW, p: pct, holes: holesCheck.checked, feat: false };
    if (re) { close(); re.take(sliceToShapes(sl, pct / 100, holesCheck.checked, fileName, "file", cut, true)); return; }
    const shapes = sliceToShapes(sl, pct / 100, holesCheck.checked, fileName, newId(), cut);
    state.shapes = [...state.shapes, ...shapes];
    state.selectedShapeIds = shapes.map((s: any) => s.id);
    appendToConsole(
      t("stl.inserted", { view: VIEW_LABELS(view), h: (sl.height - vc.minW).toFixed(2), pct, outer: sl.outerCount, holes: holesCheck.checked ? sl.holeCount : 0 }) +
      (sl.openCount ? " " + t("stl.insertedOpen", { n: sl.openCount }) : "")
    );
    close();
    updateDimensionInputs(null);
    redraw();
  });

  // Start: Ansicht "Oben" mit automatisch gesuchter Höhe
  applyView("top");
  // Neu einlesen: wie beim letzten Mal
  const st = re?.start;
  if (st) {
    overlay.querySelectorAll<HTMLButtonElement>(".stl-view-btn").forEach(x => x.classList.toggle("active", x.dataset.view === st.v));
    scaleInput.value = String(st.p);
    holesCheck.checked = st.holes;
    applyView(st.v as StlView);
    if (!st.feat) setSliderToHeight(vc.minW + st.h);
    if (st.feat) { featCheck.checked = true; featCheck.dispatchEvent(new Event("change")); } else update();
  }
}

/**
 * Wandelt das Schnitt-Ergebnis in Formen für den Arbeitsbereich um.
 * Das Teil wird 10 mm vom Nullpunkt (unten links) entfernt abgelegt.
 * `run`/`cut` = Herkunft (reimportMatch.ts): Lage im Modell (u, v × Faktor). `raw` = nicht ablegen, in Modell-Koordinaten lassen.
 */
function sliceToShapes(slice: SliceResult, factor: number, withHoles: boolean, fileName: string, run: string, cut: MeshCut, raw = false): any[] {
  const MARGIN_MM = 10;
  const toFile = fileFrame(slice.minU, slice.minV, factor, MARGIN_MM);
  const shapes: any[] = [];

  for (const loop of slice.loops) {
    if (loop.isHole && !withHoles) continue;
    const points = loop.points.map(p => ({
      x: ((p.u - slice.minU) * factor + MARGIN_MM) * MM_TO_PIXEL,
      y: ((p.v - slice.minV) * factor + MARGIN_MM) * MM_TO_PIXEL
    }));
    const mode = !loop.closed ? "on-line" : loop.isHole ? "inside" : "outside";
    const s = createPolyline(raw ? points.map(p => applyPt(toFile, p)) : points, loop.closed, mode, { source: fileName });
    stampImport(s, raw ? null : toFile, { f: run, m: cut });
    shapes.push(s);
  }
  // Jedes Teil (Außenkontur + Löcher) als eigene Gruppe
  checkedPartGroups(shapes, assignPartGroups); // also done by Rust (editmath.rs) to compare
  return shapes;
}

/** Erkannte Formen → Fräs-Formen mit Art und Tiefe (Taschen zuerst, dann Löcher, Umriss zuletzt) */
function featuresToShapes(f: FeatureResult, factor: number, fileName: string, run: string, cut: MeshCut, raw = false): any[] {
  const MARGIN_MM = 10;
  const toFile = fileFrame(f.minU, f.minV, factor, MARGIN_MM);
  const order = { pocket: 0, inside: 1, outside: 2 };
  const shapes = [...f.features].sort((a, b) => order[a.kind] - order[b.kind] || a.depth - b.depth).map(x => {
    const points = x.points.map(p => ({
      x: ((p.u - f.minU) * factor + MARGIN_MM) * MM_TO_PIXEL,
      y: ((p.v - f.minV) * factor + MARGIN_MM) * MM_TO_PIXEL
    }));
    const s = createPolyline(raw ? points.map(p => applyPt(toFile, p)) : points, true, x.kind, { source: fileName, millingDepth: -+(x.depth * factor).toFixed(3) });
    stampImport(s, raw ? null : toFile, { f: run, m: cut, d: s.millingDepth });
    return s;
  });
  checkedPartGroups(shapes, assignPartGroups); // also done by Rust (editmath.rs) to compare
  return shapes;
}

/** Bett → Modell: dort, wo das Teil im Modell liegt (nur verschoben) */
function fileFrame(minU: number, minV: number, factor: number, margin: number): Mat {
  return [1, 0, 0, 1, (minU * factor - margin) * MM_TO_PIXEL, (minV * factor - margin) * MM_TO_PIXEL];
}

function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
}
