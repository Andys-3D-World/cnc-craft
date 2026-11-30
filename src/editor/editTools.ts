/**
 * BEARBEITUNGS-WERKZEUGE MIT EIGENEM FENSTER: Array, …
 * Die Rechnung liegt jeweils in einem eigenen Modul mit Tests; hier nur Oberfläche und Übernahme in die Zeichnung.
 * Vorschau über livePreview (nicht in app().shapes), daher ergibt jede Übernahme genau einen Rückgängig-Schritt.
 */
import { perforate, spotsOnPath } from "./perforate";
import { app, bedSizeMm, screenDist, toWorld } from "./editorState";
import { checkpoint } from "./history";
import { selectedShapes } from "./selection";
import { snapPoint } from "./snap";
import { makeCopies } from "./commands";
import { prepareLinkSources } from "./linked";
import { livePreview } from "./livePreview";
import { gridOffsets, gridStep, polarPlacements } from "./arrayGeom";
import { simplifyPath } from "./simplify";
import { findDuplicates } from "./dedupe";
import { normalizePath, piecesFromSpans } from "./trim";
import { dedupeSummary, path as rustPath } from "./pathOpsRust";
import { dialogCalc } from "../dialogCalc";
import { gridSummary, polarSummary } from "./layoutOpsRust";
import { checkEditMath, plateSummary, printCutSummary } from "./editMathRust";
import { checkInputs } from "./inputsRust";
import { rustNowReady, sureNow } from "../wasm/rustNow";
import { machineKind } from "./overlay";
import { createImageShape } from "../raster/imageShape";
import { NO_ADJUST, presetSettings } from "../raster/dither";
import { getLayers } from "../laserLayers";
import { MAX_IMAGE_PX, rasterPlan } from "./toImage";
import { applyFit, fitProblem, orderMarks, plateFit, plateProblem, twoPointFit } from "./printCut";
import { machine } from "../machine";
import { isLaser, isPlasma } from "../machineMode";
import { CutDir, cutDirOf, cutMark, cutStartOf, effectiveDirection, fractionAt, isClimb } from "../cutSetting";
import { createPolyline, newId, MM_TO_PIXEL, Path, Pt, distanceToShape, groupBounds, rotateShape, shapeBounds, shapeToPaths, shearShape, translateShape, updatePolylineBounds } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { t } from "../i18n/i18n";
import { openToolPanel, rowCss, checkCss, ToolPanel } from "../ui/toolPanel";
import { icon } from "../ui/icons";
import { esc } from "../setupSheet";

let redrawFn: () => void = () => {};
let log: (s: string) => void = () => {};
let canvasEl: HTMLCanvasElement | null = null;

export function initEditTools(canvas: HTMLCanvasElement, redraw: () => void, appendToConsole: (s: string) => void) {
  canvasEl = canvas;
  redrawFn = redraw;
  log = appendToConsole;
}

function commit() {
  updateDimensionInputs(null);
  redrawFn();
  checkpoint();
}

/** Umrisse einer Form für die Vorschau; Bilder haben keine Linien, von ihnen zeigen wir den Rahmen */
function outlineOf(s: any): Path[] {
  const paths = shapeToPaths(s);
  if (paths.length) return paths;
  const b = shapeBounds(s);
  return b ? [{ closed: true, pts: [{ x: b.minX, y: b.minY }, { x: b.maxX, y: b.minY }, { x: b.maxX, y: b.maxY }, { x: b.minX, y: b.maxY }] }] : [];
}

/** Nächster Klick auf die Zeichenfläche liefert einen Punkt (mit Fang) und wählt nichts aus */
function pickPoint(onPick: (p: Pt) => void) {
  const c = canvasEl;
  if (!c) return;
  const cancel = () => { window.removeEventListener("mousedown", down, true); window.removeEventListener("keydown", key, true); c.style.cursor = ""; };
  const key = (e: KeyboardEvent) => { if (e.key === "Escape") { e.stopPropagation(); cancel(); } };
  const down = (e: MouseEvent) => {
    if (e.target !== c) { cancel(); return; }
    e.stopPropagation(); e.preventDefault();
    cancel();
    const r = c.getBoundingClientRect();
    const w = toWorld((e.clientX - r.left) * (c.width / r.width), (e.clientY - r.top) * (c.height / r.height));
    const sn = snapPoint(w.x, w.y);
    onPick({ x: sn.x, y: sn.y });
  };
  c.style.cursor = "crosshair";
  window.addEventListener("mousedown", down, true);
  window.addEventListener("keydown", key, true);
}

// =====================================================================
// ARRAY: Raster und Kreis
// =====================================================================

const ARRAY_KEY = "cnc_craft_array";
const MAX_SETS = 2500;
const MAX_PREVIEW_POINTS = 300_000;

interface ArrayOptions {
  kind: "grid" | "polar";
  cols: number; rows: number; spacing: "gap" | "pitch"; gapX: number; gapY: number;
  count: number; total: number; rotate: boolean; linked: boolean;
}

function loadArrayOptions(): ArrayOptions {
  const def: ArrayOptions = { kind: "grid", cols: 3, rows: 2, spacing: "gap", gapX: 5, gapY: 5, count: 6, total: 360, rotate: true, linked: false };
  try { return { ...def, ...JSON.parse(localStorage.getItem(ARRAY_KEY) || "{}") }; } catch { return def; }
}

type Placement = (s: any) => void;

/** Eine Anordnung: was die Einstellungen sagen (Auftrag für Rust, Rechnung im Fenster), die Plätze rechnet calc */
interface ArrJob { kind: "grid" | "polar"; job: Record<string, unknown>; opts: ArrayOptions; center: Pt | null; rotate: boolean; ts: () => Places }
type Places = { dx: number; dy: number; angle?: number }[];

function arrayJob(p: ToolPanel, sel: any[]): ArrJob {
  const b = groupBounds(sel)!;
  const kind = p.$<HTMLSelectElement>("#arr-kind").value as "grid" | "polar";
  const old = loadArrayOptions();
  if (kind === "grid") {
    const cols = Math.max(1, Math.round(p.num("#arr-cols", 1))), rows = Math.max(1, Math.round(p.num("#arr-rows", 1)));
    const spacing = p.$<HTMLSelectElement>("#arr-spacing").value as "gap" | "pitch";
    const gapX = p.num("#arr-gapx"), gapY = p.num("#arr-gapy");
    const job = { op: "grid", spacing, sizeX: b.maxX - b.minX, sizeY: b.maxY - b.minY, gapX: gapX * MM_TO_PIXEL, gapY: gapY * MM_TO_PIXEL, cols, rows };
    const ts = () => {
      const stepX = gridStep(spacing, b.maxX - b.minX, gapX * MM_TO_PIXEL), stepY = gridStep(spacing, b.maxY - b.minY, gapY * MM_TO_PIXEL);
      return gridSummary(gridOffsets(cols, rows, stepX, stepY));
    };
    return { kind, job, ts, center: null, rotate: false, opts: { ...old, kind, cols, rows, spacing, gapX, gapY, linked: p.check("#arr-linked") } };
  }
  const count = Math.max(1, Math.round(p.num("#arr-count", 1)));
  const total = p.num("#arr-total", 360), rotate = p.check("#arr-rotate");
  const center = { x: p.num("#arr-cx") * MM_TO_PIXEL, y: p.num("#arr-cy") * MM_TO_PIXEL };
  const from = { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 };
  const job = { op: "polar", count, cx: center.x, cy: center.y, from, totalRad: (total * Math.PI) / 180 };
  const ts = () => polarSummary(polarPlacements(count, center.x, center.y, from, (total * Math.PI) / 180));
  return { kind, job, ts, center, rotate, opts: { ...old, kind, count, total, rotate, linked: p.check("#arr-linked") } };
}

/** Liste der Kopien (je eine Funktion, die eine geklonte Form an ihren Platz bringt) aus den gerechneten Plätzen */
function placementsOf(aj: ArrJob, places: Places): Placement[] {
  if (aj.kind === "grid") return places.map(o => (s: any) => translateShape(s, o.dx, o.dy));
  const c = aj.center!;
  return places.map(q => (s: any) => { if (aj.rotate) rotateShape(s, c.x, c.y, q.angle ?? 0); else translateShape(s, q.dx, q.dy); });
}

export function openArrayDialog() {
  const sel = selectedShapes();
  if (!sel.length) { log(t("array.selectFirst")); return; }
  const b = groupBounds(sel);
  if (!b) { log(t("array.selectFirst")); return; }
  const o = loadArrayOptions();
  // Mittelpunkt vorbelegen: unter der Auswahl, so bleibt die Auswahl oben im Kreis
  const cxMm = (b.minX + b.maxX) / 2 / MM_TO_PIXEL;
  const cyMm = (b.minY - Math.max(b.maxY - b.minY, 20 * MM_TO_PIXEL)) / MM_TO_PIXEL;
  const fmt = (v: number) => String(Math.round(v * 100) / 100);
  const input = (id: string, val: number, step: string, extra = "") => `<input id="${id}" type="number" value="${val}" step="${step}" ${extra} style="width:90px;">`;
  const body = `
    <div style="font-size:0.8rem;color:var(--text-muted);">${t("array.scope", { n: sel.length })}</div>
    <label style="${rowCss}">${t("array.kind")}
      <select id="arr-kind" style="width:150px;">
        <option value="grid">${t("array.grid")}</option>
        <option value="polar">${t("array.polar")}</option>
      </select></label>
    <div id="arr-grid" style="display:flex;flex-direction:column;gap:8px;">
      <label style="${rowCss}">${t("array.cols")}${input("arr-cols", o.cols, "1", 'min="1" max="500"')}</label>
      <label style="${rowCss}">${t("array.rows")}${input("arr-rows", o.rows, "1", 'min="1" max="500"')}</label>
      <label style="${rowCss}">${t("array.spacing")}
        <select id="arr-spacing" style="width:150px;">
          <option value="gap">${t("array.gap")}</option>
          <option value="pitch">${t("array.pitch")}</option>
        </select></label>
      <label style="${rowCss}">${t("array.gapX")}${input("arr-gapx", o.gapX, "0.5")}</label>
      <label style="${rowCss}">${t("array.gapY")}${input("arr-gapy", o.gapY, "0.5")}</label>
    </div>
    <div id="arr-polar" style="display:flex;flex-direction:column;gap:8px;">
      <label style="${rowCss}">${t("array.count")}${input("arr-count", o.count, "1", 'min="1" max="999"')}</label>
      <label style="${rowCss}">${t("array.total")}${input("arr-total", o.total, "15")}</label>
      <label style="${rowCss}">${t("array.centerX")}${input("arr-cx", Number(fmt(cxMm)), "1")}</label>
      <label style="${rowCss}">${t("array.centerY")}${input("arr-cy", Number(fmt(cyMm)), "1")}</label>
      <button id="arr-pick" type="button" class="btn-secondary" style="display:flex;gap:6px;align-items:center;justify-content:center;">${icon("measure", 14)}${t("array.pick")}</button>
      <label style="${checkCss}"><input id="arr-rotate" type="checkbox" ${o.rotate ? "checked" : ""}> ${t("array.rotate")}</label>
    </div>
    <label style="${checkCss}" title="${esc(t("dup.linkedHint"))}"><input id="arr-linked" type="checkbox" ${o.linked ? "checked" : ""}> ${t("dup.linked")}</label>`;
  // in der App rechnet Rust die Plätze (layoutops.rs, op "grid" / "polar"), sonst arrayGeom.ts
  let tp: ToolPanel | null = null, panelClosed = false, applying = false;
  const calc = dialogCalc<ArrJob, Places>("layout_check", aj => ({ job: aj.job }), aj => aj.ts(), (r, aj) => showArray(r, aj));
  openToolPanel({
    id: "array-panel", ico: "array", title: t("array.title"), body, ok: "✔ " + t("array.run"), redraw: redrawFn,
    onChange: p => {
      tp = p;
      const kind = p.$<HTMLSelectElement>("#arr-kind").value;
      p.$("#arr-grid").style.display = kind === "grid" ? "flex" : "none";
      p.$("#arr-polar").style.display = kind === "polar" ? "flex" : "none";
      calc.request(arrayJob(p, sel));
    },
    onClose: () => { panelClosed = true; calc.close(); },
    onOk: async p => {
      if (applying) return false;
      calc.request(arrayJob(p, sel));
      applying = true;
      const got = await calc.settle().finally(() => { applying = false; });
      if (panelClosed) return;
      if (!got) return false;
      const list = placementsOf(got.o, got.r), opts = got.o.opts;
      if (list.length + 1 > MAX_SETS) return false;
      if (!list.length) { log(t("array.nothing")); return; }
      try { localStorage.setItem(ARRAY_KEY, JSON.stringify(opts)); } catch { /* egal */ }
      const st = app();
      const copies: any[] = [];
      const from = opts.linked ? prepareLinkSources(sel) : sel;
      for (const place of list) {
        const set = makeCopies(from, 0, opts.linked);
        set.forEach(place);
        copies.push(...set);
      }
      st.shapes = [...st.shapes, ...copies];
      st.selectedShapeIds = [...sel.map((s: any) => s.id), ...copies.map(c => c.id)];
      log(t("array.done", { n: list.length }));
      if (opts.linked) log(t("link.made", { n: list.length }));
      commit();
    }
  });
  function showArray(places: Places, aj: ArrJob) {
      const p = tp;
      if (!p || panelClosed) return;
      const list = placementsOf(aj, places), center = aj.center;
      const sets = list.length + 1;
      const tooMany = sets > MAX_SETS;
      // Vorschau: Umrisse; wird es zu viel, nur die Rahmen
      const base = sel.flatMap(outlineOf);
      const pts = base.reduce((n, q) => n + q.pts.length, 0);
      const outlines: Path[] = pts * sets <= MAX_PREVIEW_POINTS ? base : sel.flatMap(s => { const r = outlineOf(s); return r.length ? [boxOf(r)] : []; });
      const carrier = { type: "polyline", points: [] as Pt[], closed: false, x: 0, y: 0, w: 0, h: 0 };
      const out: Path[] = [];
      if (!tooMany) for (const place of list) for (const q of outlines) {
        carrier.points = q.pts.map(k => ({ ...k }));
        place(carrier);
        out.push({ pts: carrier.points, closed: q.closed });
      }
      livePreview.paths = out;
      livePreview.dots = center ? [center] : [];
      if (tooMany) { p.info(t("array.tooMany", { max: MAX_SETS }), true); return; }
      const all = [...out, ...base];
      const bed = bedSizeMm();
      let off = false;
      for (const q of all) for (const k of q.pts) if (k.x < -0.01 || k.y < -0.01 || k.x > bed.w * MM_TO_PIXEL + 0.01 || k.y > bed.h * MM_TO_PIXEL + 0.01) { off = true; break; }
      p.info(off ? t("array.offBed", { n: list.length }) : t("array.info", { n: list.length }), off);
      redrawFn();
  }
  const panel = document.getElementById("array-panel")!;
  (panel.querySelector("#arr-kind") as HTMLSelectElement).value = o.kind;
  (panel.querySelector("#arr-spacing") as HTMLSelectElement).value = o.spacing;
  panel.dispatchEvent(new Event("change"));
  panel.querySelector("#arr-pick")!.addEventListener("click", () => {
    log(t("array.pickHint"));
    pickPoint(q => {
      (panel.querySelector("#arr-cx") as HTMLInputElement).value = fmt(q.x / MM_TO_PIXEL);
      (panel.querySelector("#arr-cy") as HTMLInputElement).value = fmt(q.y / MM_TO_PIXEL);
      panel.dispatchEvent(new Event("change"));
    });
  });
}

// =====================================================================
// AUF STRECKE VERTEILEN und PERFORATION
// =====================================================================

const PATHCOPY_KEY = "cnc_craft_path_copies";
const PERF_KEY = "cnc_craft_perforate";
const MAX_PIECES = 20000;

const pathLength = (q: Path) => q.pts.reduce((n, k, i) => (i ? n + Math.hypot(k.x - q.pts[i - 1].x, k.y - q.pts[i - 1].y) : 0), 0);

/** Die Strecke ist die längste offene Linie der Auswahl, sonst die längste geschlossene; alles andere wird verteilt */
function splitPathAndParts(sel: any[]): { path: any; parts: any[] } | null {
  const inGroup = (s: any) => sel.filter(o => o.groupId && o.groupId === s.groupId).length > 1;
  const single = sel.filter(s => s.type !== "image" && !inGroup(s));
  const score = (s: any) => { const q = shapeToPaths(s)[0]; return q ? (q.closed ? 0 : 1e12) + pathLength(q) : -1; };
  const path = single.reduce((a: any, s: any) => (!a || score(s) > score(a) ? s : a), null);
  if (!path) return null;
  const parts = sel.filter(s => s !== path);
  return parts.length ? { path, parts } : null;
}

export function openCopiesOnPathDialog() {
  const sel = selectedShapes();
  const pick = splitPathAndParts(sel);
  if (!pick) { log(t("pathcopy.selectFirst")); return; }
  const q = shapeToPaths(pick.path)[0];
  const b = groupBounds(pick.parts)!;
  const from = { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 };
  let o = { count: 8, rotate: true, remove: true };
  try { o = { ...o, ...JSON.parse(localStorage.getItem(PATHCOPY_KEY) || "{}") }; } catch { /* egal */ }
  const countOf = (p: ToolPanel) => Math.max(1, Math.min(MAX_SETS, Math.round(p.num("#pc-count", 1))));
  // in der App rechnet Rust die Stellen auf dem Pfad (pathops.rs, op "spots"), sonst perforate.ts
  type Spot = { x: number; y: number; angle: number };
  const rustQ = rustPath(q);
  let panel: ToolPanel | null = null, panelClosed = false, applying = false;
  const calc = dialogCalc<number, Spot[]>("path_op_check", count => ({ job: { op: "spots", path: rustQ, count } }),
    count => spotsOnPath(q.pts, q.closed, count).map(sp => ({ x: sp.x, y: sp.y, angle: sp.angle })), list => showSpots(list));
  const placeFor = (spot: { x: number; y: number; angle: number }, first: number, rotate: boolean): Placement => s => {
    translateShape(s, spot.x - from.x, spot.y - from.y);
    if (rotate) rotateShape(s, spot.x, spot.y, spot.angle - first);
  };
  openToolPanel({
    id: "pathcopy-panel", ico: "copiesOnPath", title: t("pathcopy.title"), ok: "✔ " + t("pathcopy.run"), redraw: redrawFn,
    body: `
      <div style="font-size:0.8rem;color:var(--text-muted);">${t("pathcopy.scope", { n: pick.parts.length })}</div>
      <label style="${rowCss}">${t("array.count")}<input id="pc-count" type="number" value="${o.count}" min="1" max="${MAX_SETS}" step="1" style="width:90px;"></label>
      <label style="${checkCss}"><input id="pc-rotate" type="checkbox" ${o.rotate ? "checked" : ""}> ${t("pathcopy.rotate")}</label>
      <label style="${checkCss}"><input id="pc-remove" type="checkbox" ${o.remove ? "checked" : ""}> ${t("pathcopy.remove")}</label>`,
    onChange: p => { panel = p; calc.request(countOf(p)); },
    onClose: () => { panelClosed = true; calc.close(); },
    onOk: async p => {
      if (applying) return false;
      calc.request(countOf(p));
      applying = true;
      const got = await calc.settle().finally(() => { applying = false; });
      if (panelClosed) return;
      if (!got) return false;
      const list = got.r, rotate = p.check("#pc-rotate"), remove = p.check("#pc-remove");
      if (!list.length) return false;
      try { localStorage.setItem(PATHCOPY_KEY, JSON.stringify({ count: list.length, rotate, remove })); } catch { /* egal */ }
      const st = app(), copies: any[] = [];
      for (const spot of list) { const set = makeCopies(pick.parts, 0); set.forEach(placeFor(spot, list[0].angle, rotate)); copies.push(...set); }
      const gone = new Set(remove ? pick.parts.map((s: any) => s.id) : []);
      st.shapes = [...st.shapes.filter((s: any) => !gone.has(s.id)), ...copies];
      st.selectedShapeIds = copies.map(c => c.id);
      log(t("pathcopy.done", { n: list.length }));
      commit();
    }
  });
  const showSpots = (list: Spot[]) => {
      const p = panel;
      if (!p || panelClosed) return;
      const rotate = p.check("#pc-rotate"), base = pick.parts.flatMap(outlineOf), out: Path[] = [];
      const carrier = { type: "polyline", points: [] as Pt[], closed: false, x: 0, y: 0, w: 0, h: 0 };
      if (base.reduce((n, k) => n + k.pts.length, 0) * list.length <= MAX_PREVIEW_POINTS) for (const spot of list) for (const k of base) {
        carrier.points = k.pts.map(c => ({ ...c }));
        placeFor(spot, list[0]?.angle ?? 0, rotate)(carrier);
        out.push({ pts: carrier.points, closed: k.closed });
      }
      livePreview.paths = out;
      p.info(t("pathcopy.info", { n: list.length, l: (pathLength(q) / MM_TO_PIXEL).toFixed(0) }));
      redrawFn();
  };
}

export function openPerforateDialog() {
  const sel = selectedShapes().filter((s: any) => s.type !== "image");
  if (!sel.length) { log(t("perf.selectFirst")); return; }
  let o = { cut: 5, gap: 1 };
  try { o = { ...o, ...JSON.parse(localStorage.getItem(PERF_KEY) || "{}") }; } catch { /* egal */ }
  const sizes = (p: ToolPanel) => ({ cut: Math.max(0.1, p.num("#pf-cut", 5)) * MM_TO_PIXEL, gap: Math.max(0.05, p.num("#pf-gap", 1)) * MM_TO_PIXEL });
  // in der App teilt Rust die Linien (pathops.rs, op "perforateEach": je Form ihre Teile), sonst perforate.ts
  type Each = Pt[][][];
  const shapesForRust = sel.map((s: any) => shapeToPaths(s).map(rustPath));
  let tp: ToolPanel | null = null, panelClosed = false, applying = false;
  const showRes = (each: Each) => {
    const p = tp;
    if (!p || panelClosed) return;
    const n = each.reduce((c, k) => c + k.length, 0);
    const tooMany = n > MAX_PIECES;
    livePreview.paths = tooMany ? [] : each.flatMap(k => k.map(pts => ({ pts, closed: false })));
    p.info(tooMany ? t("perf.tooMany", { max: MAX_PIECES }) : t("perf.info", { n }), tooMany);
    redrawFn();
  };
  const calc = dialogCalc<{ cut: number; gap: number }, Each>("path_op_check", z => ({ job: { op: "perforateEach", shapes: shapesForRust, ...z } }),
    z => sel.map((s: any) => shapeToPaths(s).flatMap(q => perforate(q.pts, q.closed, z.cut, z.gap))), showRes,
    { usable: r => Array.isArray(r) && r.length === sel.length });
  openToolPanel({
    id: "perforate-panel", ico: "perforate", title: t("perf.title"), ok: "✔ " + t("perf.run"), redraw: redrawFn,
    body: `
      <div style="font-size:0.8rem;color:var(--text-muted);">${t("perf.hint")}</div>
      <label style="${rowCss}">${t("perf.cut")}<input id="pf-cut" type="number" value="${o.cut}" min="0.1" step="0.5" style="width:90px;"></label>
      <label style="${rowCss}">${t("perf.gap")}<input id="pf-gap" type="number" value="${o.gap}" min="0.05" step="0.1" style="width:90px;"></label>`,
    onChange: p => { tp = p; calc.request(sizes(p)); },
    onClose: () => { panelClosed = true; calc.close(); },
    onOk: async p => {
      if (applying) return false;
      calc.request(sizes(p));
      applying = true;
      const got = await calc.settle().finally(() => { applying = false; });
      if (panelClosed) return;
      if (!got) return false;
      const all = sel.map((s: any, k: number) => ({ s, parts: got.r[k] }));
      if (all.reduce((c, k) => c + k.parts.length, 0) > MAX_PIECES) return false;
      try { localStorage.setItem(PERF_KEY, JSON.stringify({ cut: p.num("#pf-cut", 5), gap: p.num("#pf-gap", 1) })); } catch { /* egal */ }
      const st = app(), made: any[] = [];
      for (const { s, parts } of all) {
        const groupId = "perf-" + newId();
        const keep = { ...(s.laserLayerId ? { laserLayerId: s.laserLayerId } : {}), ...(s.millingDepth !== undefined ? { millingDepth: s.millingDepth } : {}), ...(s.toolId ? { toolId: s.toolId } : {}), ...(s.source ? { source: s.source } : {}), groupId };
        for (const pts of parts) made.push(createPolyline(pts.map(c => ({ x: c.x, y: c.y })), false, "on-line", keep));
      }
      const gone = new Set(sel.map((s: any) => s.id));
      st.shapes = [...st.shapes.filter((s: any) => !gone.has(s.id)), ...made];
      st.selectedShapeIds = made.map(s => s.id);
      log(t("perf.done", { n: made.length }));
      commit();
    }
  });
}

function boxOf(paths: Path[]): Path {
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  for (const q of paths) for (const k of q.pts) { minX = Math.min(minX, k.x); maxX = Math.max(maxX, k.x); minY = Math.min(minY, k.y); maxY = Math.max(maxY, k.y); }
  return { closed: true, pts: [{ x: minX, y: minY }, { x: maxX, y: minY }, { x: maxX, y: maxY }, { x: minX, y: maxY }] };
}

// =====================================================================
// FORM VEREINFACHEN: Punkte sparen mit einstellbarer Toleranz
// =====================================================================

const SIMPLIFY_KEY = "cnc_craft_simplify_tol";
const MAX_PREVIEW_DOTS = 4000;

export function openSimplifyDialog() {
  const list = selectedShapes().filter((s: any) => s.type === "polyline" && s.points.length > 2);
  if (!list.length) { log(t("simplify.select")); return; }
  let start = 0.05;
  try { start = Number(localStorage.getItem(SIMPLIFY_KEY)) || start; } catch { /* egal */ }
  const before = list.reduce((n: number, s: any) => n + s.points.length, 0);
  const tolOf = (p: ToolPanel) => Math.max(0.001, p.num("#sim-tol", start)) * MM_TO_PIXEL;
  // in der App vereinfacht Rust (pathops.rs, op "simplify"), sonst simplify.ts; Rust bekommt Kopien der Punkte
  const rustList = list.map((s: any) => rustPath({ pts: s.points, closed: s.closed }));
  let tp: ToolPanel | null = null, panelClosed = false, applying = false;
  const calc = dialogCalc<number, Pt[][]>("path_op_check", tol => ({ job: { op: "simplify", list: rustList, tol } }),
    tol => list.map((s: any) => simplifyPath(s.points, !!s.closed, tol)), res => showRes(res));
  const showRes = (res: Pt[][]) => {
    const p = tp;
    if (!p || panelClosed) return;
    const after = res.reduce((n, q) => n + q.length, 0);
    livePreview.ghost = list.map((s: any) => ({ pts: s.points, closed: !!s.closed }));
    livePreview.paths = res.map((pts, i) => ({ pts, closed: !!list[i].closed }));
    livePreview.dots = after <= MAX_PREVIEW_DOTS ? res.flat() : [];
    p.info(t("simplify.info", { before, after, pct: before ? Math.round((1 - after / before) * 100) : 0 }));
    redrawFn();
  };
  openToolPanel({
    id: "simplify-panel", ico: "simplify", title: t("simplify.title"), ok: "✔ " + t("simplify.run"), redraw: redrawFn,
    body: `
      <div style="font-size:0.8rem;color:var(--text-muted);">${t("simplify.scope", { n: list.length })}</div>
      <label style="${rowCss}">${t("simplify.tol")}<input id="sim-tol" type="number" value="${start}" min="0.001" step="0.01" style="width:90px;"></label>
      <input id="sim-range" type="range" min="-3" max="0.7" step="0.01" value="${Math.log10(start)}">
      <div style="font-size:0.78rem;color:var(--text-muted);">${t("simplify.hint")}</div>`,
    onChange: p => { tp = p; calc.request(tolOf(p)); },
    onClose: () => { panelClosed = true; calc.close(); },
    onOk: async p => {
      if (applying) return false;
      calc.request(tolOf(p));
      applying = true;
      const got = await calc.settle().finally(() => { applying = false; });
      if (panelClosed) return;
      if (!got) return false;
      const res = got.r;
      const tolMm = Math.max(0.001, p.num("#sim-tol", start));
      try { localStorage.setItem(SIMPLIFY_KEY, String(tolMm)); } catch { /* egal */ }
      const after = res.reduce((n, q) => n + q.length, 0);
      list.forEach((s: any, i: number) => {
        if (res[i].length === s.points.length) return;
        s.points = res[i];
        delete s.bez; // die Griffe passen nicht mehr zu den neuen Punkten
        updatePolylineBounds(s);
      });
      log(t("simplify.done", { before, after }));
      commit();
    }
  });
  const panel = document.getElementById("simplify-panel")!;
  const num = panel.querySelector("#sim-tol") as HTMLInputElement, range = panel.querySelector("#sim-range") as HTMLInputElement;
  range.addEventListener("input", () => { num.value = String(Number(Math.pow(10, Number(range.value)).toPrecision(2))); });
  num.addEventListener("input", () => { const v = parseFloat(num.value); if (v > 0) range.value = String(Math.log10(v)); });
}

// =====================================================================
// STARTPUNKT UND RICHTUNG (Rechnung und Regeln: cutSetting.ts)
// =====================================================================

const contourOf = (s: any) => s.type !== "image" && shapeToPaths(s).some(q => q.pts.length >= 2);

/** Richtung umdrehen: gegenüber dem, was gerade gilt, und ab dann fest */
export function reverseDirection() {
  const list = selectedShapes().filter(contourOf);
  if (!list.length) { log(t("cut.select")); return; }
  const kind = machineKind();
  list.forEach((s: any) => {
    const e = effectiveDirection(s, kind);
    s.cutDir = e.closed ? (e.ccw ? "cw" : "ccw") : (e.forward ? "reverse" : "forward");
  });
  log(t("cut.reversed", { n: list.length }));
  commit();
}

export function openCutStartDialog() {
  const list = selectedShapes().filter(contourOf);
  if (!list.length) { log(t("cut.select")); return; }
  const kind = machineKind();
  const anyClosed = list.some((s: any) => shapeToPaths(s)[0].closed), anyOpen = list.some((s: any) => !shapeToPaths(s)[0].closed);
  // Stand im Fenster; erst OK schreibt in die Formen
  const starts = new Map<string, number | null>(list.map((s: any) => [s.id, cutStartOf(s)]));
  const dirs = new Map<string, CutDir | null>(list.map((s: any) => [s.id, cutDirOf(s)]));
  const first = (open: boolean) => { const s = list.find((q: any) => shapeToPaths(q)[0].closed !== open); return s ? cutDirOf(s) || "" : ""; };
  const select = (id: string, label: string, opts: [string, string][], val: string) => `
    <label style="${rowCss}">${label}
      <select id="${id}" style="width:160px;">${opts.map(([v, l]) => `<option value="${v}"${v === val ? " selected" : ""}>${l}</option>`).join("")}</select></label>`;
  const body = `
    <div style="font-size:0.8rem;color:var(--text-muted);">${t("cut.hint", { n: list.length })}</div>
    ${anyClosed ? select("cut-closed", t("cut.dirClosed"), [["", t("cut.auto")], ["cw", t("cut.cw")], ["ccw", t("cut.ccw")]], first(false)) : ""}
    ${anyOpen ? select("cut-open", t("cut.dirOpen"), [["", t("cut.auto")], ["forward", t("cut.forward")], ["reverse", t("cut.reverse")]], first(true)) : ""}
    <button id="cut-reset" type="button" class="btn-secondary">${t("cut.reset")}</button>
    <div style="font-size:0.78rem;color:var(--text-muted);">${t("cut.rule." + kind)}</div>`;
  /** Zustand aus dem Fenster auf einen Klon rechnen (für Pfeil und Anzeige) */
  const preview = (s: any) => {
    const copy = { ...s };
    const d = dirs.get(s.id), f = starts.get(s.id);
    if (d) copy.cutDir = d; else delete copy.cutDir;
    if (f !== null && f !== undefined) copy.cutStart = f; else delete copy.cutStart;
    return copy;
  };
  const clickHandler = (e: MouseEvent) => {
    const c = canvasEl;
    if (!c || e.target !== c || e.button !== 0) return;
    e.stopPropagation(); e.preventDefault();
    const r = c.getBoundingClientRect();
    const w = toWorld((e.clientX - r.left) * (c.width / r.width), (e.clientY - r.top) * (c.height / r.height));
    const sn = snapPoint(w.x, w.y);
    const at = { x: sn.x, y: sn.y };
    // nächste ausgewählte Kontur
    let best: any = null, bestD = Infinity;
    for (const s of list) { const d = distanceToShape(at.x, at.y, s); if (d < bestD) { bestD = d; best = s; } }
    if (!best || bestD > screenDist(14)) { log(t("cut.missed")); return; }
    const p = shapeToPaths(best)[0];
    if (p.closed) starts.set(best.id, fractionAt(p.pts, true, at));
    else {
      // offene Linie: Start = das nähere Ende, daraus folgt die Richtung
      const a = p.pts[0], b = p.pts[p.pts.length - 1];
      dirs.set(best.id, Math.hypot(a.x - at.x, a.y - at.y) <= Math.hypot(b.x - at.x, b.y - at.y) ? "forward" : "reverse");
      const sel = document.querySelector("#cut-open") as HTMLSelectElement | null;
      if (sel && list.length === 1) sel.value = dirs.get(best.id)!;
    }
    panel.el.dispatchEvent(new Event("change"));
  };
  const panel = openToolPanel({
    id: "cut-start-panel", ico: "cutStart", title: t("cut.title"), body, ok: "✔ " + t("topath.run"), redraw: redrawFn,
    onChange: p => {
      livePreview.hideMarksOf = new Set(list.map((s: any) => s.id));
      livePreview.marks = list.flatMap((s: any) => { const m = cutMark(preview(s), kind); return m ? [m] : []; });
      if (kind === "mill" && list.length === 1 && shapeToPaths(list[0])[0].closed) {
        const copy = preview(list[0]);
        const climb = isClimb(copy.millingMode || "outside", effectiveDirection(copy, "mill").ccw);
        p.info(climb === null ? "" : t(climb ? "cut.runsClimb" : "cut.runsConv"));
      }
    },
    onOk: () => {
      list.forEach((s: any) => {
        const copy = preview(s);
        if (copy.cutDir) s.cutDir = copy.cutDir; else delete s.cutDir;
        if (copy.cutStart !== undefined) s.cutStart = copy.cutStart; else delete s.cutStart;
      });
      log(t("cut.done", { n: list.length }));
      commit();
    },
    onClose: () => window.removeEventListener("mousedown", clickHandler, true)
  });
  window.addEventListener("mousedown", clickHandler, true);
  // Die Auswahlfelder gelten für alle Konturen der Art, sobald man sie ändert (vorher behält jede ihre eigene Richtung)
  const onSelect = (id: string, closed: boolean) => panel.el.querySelector(id)?.addEventListener("change", e => {
    const v = (e.target as HTMLSelectElement).value as CutDir | "";
    for (const s of list as any[]) if (shapeToPaths(s)[0].closed === closed) dirs.set(s.id, v || null);
  }, true);
  onSelect("#cut-closed", true);
  onSelect("#cut-open", false);
  panel.el.querySelector("#cut-reset")!.addEventListener("click", () => {
    list.forEach((s: any) => { starts.set(s.id, null); dirs.set(s.id, null); });
    if (panel.el.querySelector("#cut-closed")) (panel.el.querySelector("#cut-closed") as HTMLSelectElement).value = "";
    if (panel.el.querySelector("#cut-open")) (panel.el.querySelector("#cut-open") as HTMLSelectElement).value = "";
    panel.el.dispatchEvent(new Event("change"));
  });
}

// =====================================================================
// SCHEREN
// =====================================================================

const SHEAR_MAX_DEG = 75;

export function openShearDialog() {
  const list = selectedShapes().filter((s: any) => s.type !== "image" && shapeToPaths(s).length);
  if (!list.length) { log(t("shear.select")); return; }
  const skippedImages = selectedShapes().length - list.length;
  const b = groupBounds(list)!;
  const cx = (b.minX + b.maxX) / 2, cy = (b.minY + b.maxY) / 2;
  const clampDeg = (v: number) => Math.max(-SHEAR_MAX_DEG, Math.min(SHEAR_MAX_DEG, v));
  const read = (p: ToolPanel) => ({
    shx: Math.tan((clampDeg(p.num("#sh-x")) * Math.PI) / 180),
    shy: Math.tan((clampDeg(p.num("#sh-y")) * Math.PI) / 180)
  });
  openToolPanel({
    id: "shear-panel", ico: "shear", title: t("shear.title"), ok: "✔ " + t("topath.run"), redraw: redrawFn,
    body: `
      <label style="${rowCss}">${t("shear.x")}<input id="sh-x" type="number" value="15" min="-${SHEAR_MAX_DEG}" max="${SHEAR_MAX_DEG}" step="1" style="width:90px;"></label>
      <label style="${rowCss}">${t("shear.y")}<input id="sh-y" type="number" value="0" min="-${SHEAR_MAX_DEG}" max="${SHEAR_MAX_DEG}" step="1" style="width:90px;"></label>
      <div style="font-size:0.78rem;color:var(--text-muted);">${t("shear.hint")}</div>`,
    onChange: p => {
      const { shx, shy } = read(p);
      const f = (q: Pt): Pt => ({ x: q.x + shx * (q.y - cy), y: q.y + shy * (q.x - cx) });
      livePreview.paths = list.flatMap((s: any) => shapeToPaths(s).map(q => ({ closed: q.closed, pts: q.pts.map(f) })));
      p.info(skippedImages ? t("shear.imagesSkipped", { n: skippedImages }) : "");
    },
    onOk: p => {
      const { shx, shy } = read(p);
      if (!shx && !shy) return;
      list.forEach((s: any) => shearShape(s, cx, cy, shx, shy));
      log(t("shear.done", { n: list.length }));
      commit();
    }
  });
}

// =====================================================================
// IN BILD UMWANDELN (Rechnung: toImage.ts)
// =====================================================================

const TOIMAGE_KEY = "cnc_craft_to_image";

/** Vektoren auf eine Leinwand malen: geschlossene Konturen gefüllt (Gerade/Ungerade, Löcher bleiben frei), offene als Strich */
function paintVectors(list: any[], plan: ReturnType<typeof rasterPlan>, fill: boolean, strokePx: number): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = plan.pw;
  c.height = plan.ph;
  const ctx = c.getContext("2d")!;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, plan.pw, plan.ph);
  ctx.fillStyle = "#000";
  ctx.strokeStyle = "#000";
  ctx.lineWidth = strokePx;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  const trace = (q: Path) => {
    q.pts.forEach((k, i) => {
      const px = plan.toPixel(k.x, k.y);
      if (i === 0) ctx.moveTo(px.x, px.y); else ctx.lineTo(px.x, px.y);
    });
    if (q.closed) ctx.closePath();
  };
  const paths = list.flatMap((s: any) => shapeToPaths(s)).filter(q => q.pts.length >= 2);
  if (fill) {
    ctx.beginPath();
    paths.filter(q => q.closed).forEach(trace);
    ctx.fill("evenodd");
  }
  ctx.beginPath();
  paths.filter(q => !fill || !q.closed).forEach(trace);
  ctx.stroke();
  return c;
}

export function openToImageDialog() {
  const list = selectedShapes().filter((s: any) => s.type !== "image" && shapeToPaths(s).some(q => q.pts.length >= 2));
  if (!list.length) { log(t("toimg.select")); return; }
  const b = groupBounds(list)!;
  let saved: { dpi?: number; fill?: boolean; stroke?: number; keep?: boolean } = {};
  try { saved = JSON.parse(localStorage.getItem(TOIMAGE_KEY) || "{}"); } catch { /* egal */ }
  const read = (p: ToolPanel) => ({
    dpi: Math.max(10, p.num("#ti-dpi", 254)), fill: p.check("#ti-fill"), stroke: Math.max(0.01, p.num("#ti-stroke", 0.2)), keep: p.check("#ti-keep")
  });
  let previewTimer = 0;
  openToolPanel({
    id: "to-image-panel", ico: "toImage", title: t("toimg.title"), ok: "✔ " + t("toimg.run"), redraw: redrawFn,
    body: `
      <label style="${rowCss}">${t("toimg.dpi")}<input id="ti-dpi" type="number" value="${saved.dpi ?? 254}" min="10" step="10" style="width:90px;"></label>
      <label style="${rowCss}">${t("toimg.stroke")}<input id="ti-stroke" type="number" value="${saved.stroke ?? 0.2}" min="0.01" step="0.05" style="width:90px;"></label>
      <label style="${checkCss}"><input id="ti-fill" type="checkbox" ${saved.fill === false ? "" : "checked"}> ${t("toimg.fill")}</label>
      <label style="${checkCss}"><input id="ti-keep" type="checkbox" ${saved.keep ? "checked" : ""}> ${t("toimg.keep")}</label>
      <canvas id="ti-preview" width="288" height="120" style="width:100%;background:#fff;border:1px solid var(--border-color);border-radius:6px;"></canvas>`,
    onChange: p => {
      const o = read(p);
      const plan = rasterPlan(b, o.dpi);
      if (plan.limited) p.info(t("toimg.limited", { w: plan.pw, h: plan.ph, dpi: Math.round(plan.dpi) }), true);
      else p.info(t("toimg.info", { w: plan.pw, h: plan.ph, step: plan.intervalMm.toFixed(3) }));
      clearTimeout(previewTimer);
      previewTimer = window.setTimeout(() => {
        if (!document.getElementById("to-image-panel")) return;
        // Vorschau klein rechnen, Bild in die Leinwand einpassen
        const small = rasterPlan(b, 60);
        const src = paintVectors(list, small, o.fill, Math.max(1, (o.stroke * small.dpi) / 25.4));
        const pv = p.$<HTMLCanvasElement>("#ti-preview"), ctx = pv.getContext("2d")!;
        ctx.fillStyle = "#fff";
        ctx.fillRect(0, 0, pv.width, pv.height);
        const k = Math.min(pv.width / src.width, pv.height / src.height);
        ctx.drawImage(src, (pv.width - src.width * k) / 2, (pv.height - src.height * k) / 2, src.width * k, src.height * k);
      }, 120);
    },
    onOk: async p => {
      const o = read(p);
      const plan = rasterPlan(b, o.dpi);
      // the same in Rust (inputs.rs), in the background; the picture is made with this plan
      checkInputs({ op: "rasterPlan", minX: b.minX, minY: b.minY, maxX: b.maxX, maxY: b.maxY, dpi: o.dpi, maxPx: MAX_IMAGE_PX },
        { pw: plan.pw, ph: plan.ph, dpi: plan.dpi, intervalMm: plan.intervalMm, limited: plan.limited, corners: [plan.toPixel(b.minX, b.minY), plan.toPixel(b.maxX, b.maxY), plan.toPixel((b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2)] });
      try { localStorage.setItem(TOIMAGE_KEY, JSON.stringify(o)); } catch { /* egal */ }
      const canvas = paintVectors(list, plan, o.fill, Math.max(1, (o.stroke * plan.dpi) / 25.4));
      const blob = await new Promise<Blob | null>(res => canvas.toBlob(res, "image/png"));
      if (!blob) { p.info(t("toimg.failed"), true); return false; }
      const widthMm = (b.maxX - b.minX) / MM_TO_PIXEL;
      const shape = await createImageShape("vectors.png", new Uint8Array(await blob.arrayBuffer()), widthMm, b.minX / MM_TO_PIXEL, b.minY / MM_TO_PIXEL, plan.pw);
      shape.source = t("toimg.source");
      // Vektorgrafik: harte Kanten statt Foto-Raster; im Gravur-Fenster lässt sich das wie bei jedem Bild ändern
      shape.img = { ...shape.img, preset: "bw", raster: presetSettings("bw").raster, adjust: { ...NO_ADJUST }, interval: plan.intervalMm };
      const engrave = getLayers().find(l => l.mode === "fill");
      if (engrave) shape.laserLayerId = engrave.id;
      const st = app();
      const gone = new Set(o.keep ? [] : list);
      st.shapes = [...st.shapes.filter((s: any) => !gone.has(s)), shape];
      st.selectedShapeIds = [shape.id];
      log(t("toimg.done", { w: plan.pw, h: plan.ph }));
      commit();
    },
    onClose: () => clearTimeout(previewTimer)
  });
}

// =====================================================================
// PRINT & CUT: Zeichnung an zwei Passmarken ausrichten (Rechnung: printCut.ts)
// =====================================================================
// Dieses Fenster schickt nichts an die Maschine: es liest nur die Position. Zum Anpeilen dient der vorhandene Testschuss
// (Laser-Bereich, spindlePanel.ts: nur solange gedrückt, mit Zeitgrenze), gefahren wird mit den normalen Jog-Knöpfen.

export function openPrintCutDialog() {
  if (isPlasma()) { openPlateAlignDialog(); return; }
  if (!isLaser()) { log(t("pc.laserOnly")); return; }
  const marks = selectedShapes().filter((s: any) => s.type !== "image");
  if (marks.length !== 2) { log(t("pc.select")); return; }
  const centerOf = (s: any): Pt => { const b = shapeBounds(s)!; return { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 }; };
  const [m1, m2] = orderMarks({ ...centerOf(marks[0]), shape: marks[0] }, { ...centerOf(marks[1]), shape: marks[1] });
  const mm = (v: number) => (v / MM_TO_PIXEL).toFixed(2);
  const pair = (n: 1 | 2, q: Pt) => `
    <div style="display:flex;flex-direction:column;gap:6px;padding:8px;border:1px solid var(--border-color);border-radius:8px;">
      <div style="font-size:0.85rem;font-weight:600;">${t("pc.mark", { n })} <span style="font-weight:400;color:var(--text-muted);">${t("pc.inDrawing", { x: mm(q.x), y: mm(q.y) })}</span></div>
      <div style="display:flex;gap:6px;align-items:center;">
        <label style="font-size:0.8rem;">X <input id="pc-x${n}" type="number" data-unit="mm" step="0.05" style="width:72px;"></label>
        <label style="font-size:0.8rem;">Y <input id="pc-y${n}" type="number" data-unit="mm" step="0.05" style="width:72px;"></label>
        <button id="pc-read${n}" type="button" class="btn-secondary" style="flex:1;">${t("pc.read")}</button>
      </div>
    </div>`;
  const read = (p: ToolPanel) => {
    const val = (id: string) => parseFloat(p.$(id).value);
    const b1 = { x: val("#pc-x1") * MM_TO_PIXEL, y: val("#pc-y1") * MM_TO_PIXEL }, b2 = { x: val("#pc-x2") * MM_TO_PIXEL, y: val("#pc-y2") * MM_TO_PIXEL };
    if (![b1.x, b1.y, b2.x, b2.y].every(Number.isFinite)) return null;
    return twoPointFit(m1, m2, b1, b2);
  };
  const body = `
    <div style="font-size:0.8rem;color:var(--text-muted);">${t("pc.steps")}</div>
    <div style="font-size:0.8rem;padding:8px;border-radius:8px;border:1px solid var(--lt-amber,#ffb454);color:var(--lt-amber,#ffb454);">${t("pc.lowPower")}</div>
    ${pair(1, m1)}
    ${pair(2, m2)}
    <label style="${checkCss}"><input id="pc-del" type="checkbox" checked> ${t("pc.deleteMarks")}</label>`;
  const panel = openToolPanel({
    id: "print-cut-panel", ico: "printCut", title: t("pc.title"), body, ok: "✔ " + t("pc.run"), redraw: redrawFn,
    onChange: p => {
      livePreview.dots = [m1, m2];
      const f = read(p);
      if (!f) { livePreview.paths = []; p.info(t("pc.waiting")); return; }
      const others = app().shapes.filter((s: any) => s !== m1.shape && s !== m2.shape);
      livePreview.paths = others.flatMap(outlineOf).map((q: Path) => ({ closed: q.closed, pts: q.pts.map(k => applyFit(f, k)) }));
      const problem = fitProblem(f, MM_TO_PIXEL);
      const deg = ((f.angle * 180) / Math.PI).toFixed(2);
      const info = t("pc.info", { deg, dx: mm(f.dx), dy: mm(f.dy), err: mm(Math.abs(f.lengthError)) });
      if (problem === "tooClose") p.info(t("pc.tooClose"), true);
      else if (problem === "lengthOff") p.info(t("pc.lengthOff", { err: mm(Math.abs(f.lengthError)) }), true);
      else p.info(info, Math.abs(f.lengthError) > 2 * MM_TO_PIXEL);
    },
    onOk: p => {
      const f = read(p);
      if (!f) { p.info(t("pc.waiting"), true); return false; }
      if (fitProblem(f, MM_TO_PIXEL)) return false;
      // Rust (editmath.rs, im Fenster als WebAssembly) und das Fenster rechnen die Ausrichtung beide; die Zeichnung
      // dreht und schiebt sich um Rusts Werte, wenn sie genau gleich sind, sonst um die des Fensters
      const val = (id: string) => parseFloat(p.$(id).value) * MM_TO_PIXEL;
      const a: [Pt, Pt] = [centerOf(marks[0]), centerOf(marks[1])], b1 = { x: val("#pc-x1"), y: val("#pc-y1") }, b2 = { x: val("#pc-x2"), y: val("#pc-y2") };
      const probe = [a[0], a[1], { x: 0, y: 0 }];
      const fit = sureNow("edit_math_check", { job: { op: "printCut", marks: a, b1, b2, unitsPerMm: MM_TO_PIXEL, probe } },
        () => printCutSummary(a, b1, b2, MM_TO_PIXEL, probe), "printCut").fit;
      if (!rustNowReady()) checkEditMath({ op: "printCut", marks: a, b1, b2, unitsPerMm: MM_TO_PIXEL, probe }, printCutSummary(a, b1, b2, MM_TO_PIXEL, probe));
      const st = app();
      const gone = new Set(p.check("#pc-del") ? [m1.shape, m2.shape] : []);
      st.shapes = st.shapes.filter((s: any) => !gone.has(s));
      st.shapes.forEach((s: any) => { rotateShape(s, fit.center.x, fit.center.y, fit.angle); translateShape(s, fit.dx, fit.dy); });
      st.selectedShapeIds = [];
      log(t("pc.done", { deg: ((f.angle * 180) / Math.PI).toFixed(2) }));
      commit();
    }
  });
  bindReadButtons(panel);
}

/** „Position lesen“ neben X/Y der beiden Punkte – liest nur, fährt nichts */
function bindReadButtons(panel: ToolPanel) {
  ([1, 2] as const).forEach(n => panel.$<HTMLButtonElement>(`#pc-read${n}`).addEventListener("click", () => {
    if (!machine.connected) { log(t("conn.connectFirst")); return; }
    if (machine.job.active || (machine.status.state && machine.status.state !== "Idle")) { log(t("pc.notIdle", { s: esc(machine.status.state || "") })); return; }
    panel.$(`#pc-x${n}`).value = machine.status.wpos[0].toFixed(3);
    panel.$(`#pc-y${n}`).value = machine.status.wpos[1].toFixed(3);
    panel.el.dispatchEvent(new Event("change"));
  }));
}

// =====================================================================
// PLASMA: schief liegende Platte – Zeichnung an Ecke und Kante ausrichten (Rechnung: plateFit in printCut.ts)
// =====================================================================
// Wie Print & Cut: schickt nichts an die Maschine und zündet nichts, es liest nur die Position.

function openPlateAlignDialog() {
  if (!app().shapes.length) { log(t("plate.empty")); return; }
  const mm = (v: number) => (v / MM_TO_PIXEL).toFixed(2);
  const point = (n: 1 | 2) => `
    <div style="display:flex;flex-direction:column;gap:6px;padding:8px;border:1px solid var(--border-color);border-radius:8px;">
      <div style="font-size:0.85rem;font-weight:600;">${t("plate.p" + n)}</div>
      <div style="display:flex;gap:6px;align-items:center;">
        <label style="font-size:0.8rem;">X <input id="pc-x${n}" type="number" data-unit="mm" step="0.1" style="width:72px;"></label>
        <label style="font-size:0.8rem;">Y <input id="pc-y${n}" type="number" data-unit="mm" step="0.1" style="width:72px;"></label>
        <button id="pc-read${n}" type="button" class="btn-secondary" style="flex:1;">${t("pc.read")}</button>
      </div>
    </div>`;
  const read = (p: ToolPanel) => {
    const val = (id: string) => parseFloat(p.$(id).value) * MM_TO_PIXEL;
    const c = { x: val("#pc-x1"), y: val("#pc-y1") }, e = { x: val("#pc-x2"), y: val("#pc-y2") };
    return [c.x, c.y, e.x, e.y].every(Number.isFinite) ? plateFit(c, e) : null;
  };
  const panel = openToolPanel({
    id: "plate-align-panel", ico: "printCut", title: t("plate.title"), ok: "✔ " + t("pc.run"), redraw: redrawFn,
    body: `
      <div style="font-size:0.8rem;color:var(--text-muted);">${t("plate.steps")}</div>
      <div style="font-size:0.8rem;padding:8px;border-radius:8px;border:1px solid var(--lt-amber,#ffb454);color:var(--lt-amber,#ffb454);">${t("plate.safety")}</div>
      ${point(1)}${point(2)}`,
    onChange: p => {
      const f = read(p);
      if (!f) { livePreview.paths = []; p.info(t("plate.waiting")); return; }
      livePreview.paths = app().shapes.flatMap(outlineOf).map((q: Path) => ({ closed: q.closed, pts: q.pts.map(k => applyFit(f, k)) }));
      const problem = plateProblem(f, MM_TO_PIXEL), o = applyFit(f, { x: 0, y: 0 });
      const deg = ((f.angle * 180) / Math.PI).toFixed(2);
      if (problem) p.info(t(problem === "angle" ? "plate.angle" : "pc.tooClose", { deg }), true);
      else p.info(t("plate.info", { deg, x: mm(o.x), y: mm(o.y) }));
    },
    onOk: p => {
      const f = read(p);
      if (!f) { p.info(t("plate.waiting"), true); return false; }
      if (plateProblem(f, MM_TO_PIXEL)) return false;
      // wie bei Print & Cut: Rust und Fenster beide, die Zeichnung bewegt sich um Rusts Werte, wenn sie gleich sind
      const val = (id: string) => parseFloat(p.$(id).value) * MM_TO_PIXEL;
      const c = { x: val("#pc-x1"), y: val("#pc-y1") }, e = { x: val("#pc-x2"), y: val("#pc-y2") }, probe = [{ x: 0, y: 0 }, c, e];
      const fit = sureNow("edit_math_check", { job: { op: "plate", c, e, unitsPerMm: MM_TO_PIXEL, probe } }, () => plateSummary(c, e, MM_TO_PIXEL, probe), "plate").fit;
      if (!rustNowReady()) checkEditMath({ op: "plate", c, e, unitsPerMm: MM_TO_PIXEL, probe }, plateSummary(c, e, MM_TO_PIXEL, probe));
      const st = app();
      st.shapes.forEach((s: any) => { rotateShape(s, fit.center.x, fit.center.y, fit.angle); translateShape(s, fit.dx, fit.dy); });
      log(t("plate.done", { deg: ((f.angle * 180) / Math.PI).toFixed(2) }));
      const bed = bedSizeMm(), w = bed.w * MM_TO_PIXEL, h = bed.h * MM_TO_PIXEL;
      if (st.shapes.some((s: any) => { const b = shapeBounds(s); return b && (b.minX < -0.1 || b.minY < -0.1 || b.maxX > w + 0.1 || b.maxY > h + 0.1); })) log(t("plate.out"));
      commit();
    }
  });
  bindReadButtons(panel);
}

// =====================================================================
// DOPPELTE LINIEN ENTFERNEN (Rechnung: dedupe.ts)
// =====================================================================

const DEDUPE_KEY = "cnc_craft_dedupe_tol";

export function openDedupeDialog() {
  const sel = selectedShapes();
  const base: any[] = sel.length ? sel : app().shapes;
  const list = base.filter((s: any) => s.type !== "image" && shapeToPaths(s).some(q => q.pts.length >= 2));
  if (list.length < 2) { log(t("dedupe.needTwo")); return; }
  let start = 0.01;
  try { start = Number(localStorage.getItem(DEDUPE_KEY)) || start; } catch { /* egal */ }
  const items = list.map((s: any) => ({ ref: s, path: normalizePath(shapeToPaths(s)[0]) }));
  const tolOf = (p: ToolPanel) => Math.max(0.001, p.num("#dd-tol", start)) * MM_TO_PIXEL;
  // in der App sucht Rust (pathops.rs, op "dedupe"); es antwortet mit Stellen in der Liste, hier wieder Formen daraus
  type Sum = ReturnType<typeof dedupeSummary>;
  const rustPaths = items.map(i => rustPath(i.path));
  const fromSum = (m: Sum) => ({
    removeWhole: m.removeWhole.map(i => items[i].ref),
    trims: m.trims.map(x => ({ ref: items[x.ref].ref, keep: x.keep, path: items[x.ref].path })),
    removed: m.removed
  });
  let tp: ToolPanel | null = null, panelClosed = false, applying = false;
  const showRes = (m: Sum) => {
    const p = tp;
    if (!p || panelClosed) return;
    const r = fromSum(m);
    livePreview.ghost = r.removed;
    const pieces = r.trims.length;
    p.info(r.removeWhole.length || pieces ? t("dedupe.info", { n: r.removeWhole.length, m: pieces }) : t("dedupe.none"));
    redrawFn();
  };
  const calc = dialogCalc<number, Sum>("path_op_check", tol => ({ job: { op: "dedupe", paths: rustPaths, tol } }),
    tol => dedupeSummary(items, findDuplicates(items, tol)), showRes,
    { usable: m => Array.isArray(m.removeWhole) && m.removeWhole.every(i => items[i]) && m.trims.every(x => items[x.ref]) });
  openToolPanel({
    id: "dedupe-panel", ico: "dedupe", title: t("dedupe.title"), ok: "✔ " + t("dedupe.run"), redraw: redrawFn,
    body: `
      <div style="font-size:0.8rem;color:var(--text-muted);">${sel.length ? t("dedupe.scopeSel", { n: list.length }) : t("dedupe.scopeAll", { n: list.length })}</div>
      <label style="${rowCss}">${t("dedupe.tol")}<input id="dd-tol" type="number" value="${start}" min="0.001" step="0.01" style="width:90px;"></label>
      <div style="font-size:0.78rem;color:var(--text-muted);">${t("dedupe.hint")}</div>`,
    onChange: p => { tp = p; calc.request(tolOf(p)); },
    onClose: () => { panelClosed = true; calc.close(); },
    onOk: async p => {
      if (applying) return false;
      calc.request(tolOf(p));
      applying = true;
      const got = await calc.settle().finally(() => { applying = false; });
      if (panelClosed) return;
      if (!got) return false;
      const r = fromSum(got.r);
      if (!r.removeWhole.length && !r.trims.length) { log(t("dedupe.none")); return; }
      try { localStorage.setItem(DEDUPE_KEY, String(Math.max(0.001, p.num("#dd-tol", start)))); } catch { /* egal */ }
      const st = app();
      const gone = new Set(r.removeWhole);
      const swap = new Map(r.trims.map(x => [x.ref, piecesFromSpans(x.ref, x.path, x.keep)]));
      st.shapes = st.shapes.flatMap((s: any) => gone.has(s) ? [] : swap.get(s) ?? [s]);
      const left = new Set(st.shapes.map((s: any) => s.id));
      st.selectedShapeIds = st.selectedShapeIds.filter((id: string) => left.has(id));
      log(t("dedupe.done", { n: r.removeWhole.length, m: r.trims.length }));
      commit();
    }
  });
}
