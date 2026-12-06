/**
 * 3D-IMPORT-DIALOG (STL, 3MF, OBJ, STEP): Datei laden -> Ansicht und Schnitthöhe wählen -> als 2D-Konturen einfügen.
 *
 * Farben in der Vorschau:  Blau = Außenkontur, Gelb = Loch, Rot = offene Linie (Modell undicht)
 */
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import {
  parseStl, weldMesh, viewCoords, stlBody,
  StlView, StlMesh, WeldedMesh, SliceResult
} from "./stlLoader";
import { importInApp, readInRust } from "./importers/importRust";
import { createPolyline, MM_TO_PIXEL, newId } from "./shapeTransform";
import { applyPt, type Mat } from "./linkedCopies";
import { stampImport, type MeshCut } from "./reimportMatch";
import { updateDimensionInputs } from "./uiInputs";
import { assignPartGroups } from "./editor/parts";
import { checkedPartGroups } from "./editor/editMathRust";
import { parseStep, MODEL_EXTENSIONS } from "./importers/meshImport";
import { meshInRust } from "./importers/meshRust";
import { t } from "./i18n/i18n";
import type { FeatureResult } from "./meshFeatures";
import { openCam3D } from "./ui/cam3dDialog";
import { isMill } from "./machineMode";
import { fmtLen, fmtLenShort, fmtLenU, unitName } from "./units";
import { loadRustUi } from "./rustUi";
import { smallBegin, smallPaint, smallStart } from "./rustSmallPaint";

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
  // 3MF/OBJ: nur Rust (meshimport.rs) – in der App direkt, sonst als WebAssembly
  if (ext === "3mf") mesh = await meshInRust("3mf", binary);
  else if (ext === "obj") { mesh = await meshInRust("obj", binary); appendToConsole(t("m3d.objUnits")); }
  else if (ext === "step" || ext === "stp") {
    appendToConsole(t("m3d.stepWait"));
    const t0 = performance.now();
    mesh = await parseStep(binary);
    appendToConsole(t("m3d.stepDone", { s: ((performance.now() - t0) / 1000).toFixed(1) }));
  } else {
    const buffer = binary.buffer.slice(binary.byteOffset, binary.byteOffset + binary.byteLength) as ArrayBuffer;
    mesh = parseStl(buffer);
  }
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
  // das Fenster ist ein Rust-Teil (src-ui/stlw.rs); hier nur 3D-Fräsen und das Einfügen
  let inserting = false;
  void loadRustUi().then(ui => ui!.stl_open({
    t, fileName, size, mesh, mill: isMill(), re: !!re, start: re?.start ?? null,
    fmtLen, fmtLenShort, fmtLenU, unitName, smallBegin, smallPaint, smallStart,
    cam3d: (view: StlView) => {
      const vc = viewCoords(mesh, view);
      const pos = new Float32Array(mesh.triangleCount * 9);
      for (let i = 0; i < mesh.triangleCount * 3; i++) {
        const id = mesh.tris[i];
        pos[i * 3] = vc.u[id]; pos[i * 3 + 1] = vc.v[id]; pos[i * 3 + 2] = vc.w[id];
      }
      openCam3D(fileName, pos, appendToConsole);
    },
    insert: async (job: { feat: boolean; view: StlView; pct: number; holes: boolean; minW: number; slice?: SliceResult; features?: FeatureResult; isOpen: () => boolean; close: () => void }) => {
      if (inserting) return;
      const view = job.view, close = job.close;
      if (job.feat) {
        // in the app Rust recognises the features (stlslice.rs, recognize_features), without Rust the window does
        inserting = true;
        const f = rust ? await readInRust<FeatureResult>("import_stl_features", stlBody(rust.source, rust.data, view, 0), () => job.features!,
          { usable: x => Array.isArray(x?.features) }).finally(() => { inserting = false; }) : job.features!;
        if (!job.isOpen()) return;
        if (!f.features.length) return;
        const pct = job.pct;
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
      const slice = job.slice;
      if (!slice || slice.loops.length === 0) return;
      // in the app the slice that is inserted comes from Rust (stlslice.rs, import_stl) at the same height; the live preview
      // while moving the height stays the window's
      let sl = slice;
      if (rust) {
        inserting = true;
        const at = slice;
        const r = await readInRust<{ slice: typeof at }>("import_stl", stlBody(rust.source, rust.data, view, at.height), () => ({ slice: at }),
          { usable: x => !!x?.slice && Array.isArray(x.slice.loops) && Number.isFinite(x.slice.height) }).finally(() => { inserting = false; });
        if (!job.isOpen()) return;
        sl = r.slice;
        if (sl.loops.length === 0) return;
      }
      const pct = job.pct, holes = job.holes;
      const cut: MeshCut = { v: view, h: sl.height - job.minW, p: pct, holes, feat: false };
      if (re) { close(); re.take(sliceToShapes(sl, pct / 100, holes, fileName, "file", cut, true)); return; }
      const shapes = sliceToShapes(sl, pct / 100, holes, fileName, newId(), cut);
      state.shapes = [...state.shapes, ...shapes];
      state.selectedShapeIds = shapes.map((s: any) => s.id);
      appendToConsole(
        t("stl.inserted", { view: VIEW_LABELS(view), h: (sl.height - job.minW).toFixed(2), pct, outer: sl.outerCount, holes: holes ? sl.holeCount : 0 }) +
        (sl.openCount ? " " + t("stl.insertedOpen", { n: sl.openCount }) : "")
      );
      close();
      updateDimensionInputs(null);
      redraw();
    }
  }));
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
