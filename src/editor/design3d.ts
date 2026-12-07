/**
 * ENTWURF IN 3D – nur noch die Hülle. Das Fenster selbst ist in Rust (src-ui/d3w.rs, d3w_open): Ein/Aus, Leiste, Kamera,
 * Maus (drehen, verschieben, Zoom), Tiefen-Griff, Bett, Rohteil, Wände und wann neu gerechnet wird.
 * Hier bleibt, was an TypeScript hängt: die Editor-Maus (tools.ts), das Malen der Zeichnung auf die Oberseite, G-Code und
 * Fräsergebnis (generateGcodeFull, carve, carveScene), der 3D-Körper und die Zeichen-Ausgabe (Design3dRust / Design3dGl).
 * Nur Anzeige und Bearbeitung der Formen – an die Maschine geht von hier nichts.
 */
import { t } from "../i18n/i18n";
import { app, bedSizeMm, options } from "./editorState";
import { currentTool, live, onDoubleClick, onMouseDown, updateCursor } from "./tools";
import { drawOverlay, drawStatusBar } from "./overlay";
import { checkpoint } from "./history";
import { selectedShapes } from "./selection";
import { drawEverything, modeColor } from "../render";
import { getTools } from "../toolLibrary";
import { drawTwoSided } from "../ui/twoSidedPanel";
import { drawSplit } from "../ui/splitPanel";
import { generateGcodeFull } from "../cam";
import { isLaser, isLathe, isMill, isPlasma, MODE_CHANGED } from "../machineMode";
import { machine } from "../machine";
import { isKeepOut, keepValues } from "../keepOut";
import { rotary } from "../rotary";
import { groupBounds, isClosedShape, shapeToPaths } from "../shapeTransform";
import { getStock, ownStock } from "../stock";
import { isLight } from "../theme";
import { activePlace } from "../placesStore";
import { placeView } from "../placesRust";
import { rackParts } from "../rackView";
import { layerForShape } from "../laserLayers";
import { cutForShape } from "../plasmaCuts";
import { MATERIALS, materialView } from "../materialView";
import { carve } from "../view3d/carveSim";
import { carveScene } from "../view3d/scenes";
import { lookOn } from "../view3d/look";
import { fmtLenU } from "../units";
import { updateDimensionInputs } from "../uiInputs";
import { setPlaneMouse } from "../mouseEngine";
import { openCanvasMenu } from "../ui/contextMenu";
import { Design3dGl } from "./design3dGl";
import { Design3dRust } from "./design3dRust";
import { rustUiNow } from "../rustUi";
import { rust2dSheet } from "../view2dRust";
import { allFeatures, bodyNow } from "../ui/bodyDialog";
import { shellMeshes, shellBounds } from "../view3d/solid";

/** Rust-Fenster (null = Oberfläche nicht geladen, main.ts meldet das) */
let api: { on(): boolean; paint(ctx: CanvasRenderingContext2D, canvas: HTMLCanvasElement): void } | null = null;

export function design3dOn(): boolean { return !!api?.on(); }

/** Ein Bild malen (statt der 2D-Zeichnung, aufgerufen aus main.ts) */
export function paintDesign3d(ctx: CanvasRenderingContext2D, canvas: HTMLCanvasElement) { api?.paint(ctx, canvas); }

export function initDesign3d(canvas: HTMLCanvasElement, redraw: () => void, log: (s: string) => void) {
  const ui = rustUiNow();
  if (!ui?.d3w_open) return;
  api = ui.d3w_open(canvas, {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log, redraw, modeEvent: MODE_CHANGED,
    isLathe, isLaser, isPlasma, isMill, rotaryOn: () => rotary.on, light: isLight, app, bed: bedSizeMm,
    // Schalter „Rust“: Rust zeichnet (d3.rs); geht das nicht, wie bisher
    newGl: (c: HTMLCanvasElement) => {
      const rui = options.rust2d ? rustUiNow() : null;
      let gl: Design3dGl | Design3dRust | null = rui?.Design3d ? new Design3dRust(c, rui) : null;
      if (!gl?.ok) { gl?.destroy(); gl = new Design3dGl(c); }
      return gl.ok ? { gl, rust: gl instanceof Design3dRust } : null;
    },
    // Editor-Maus
    setPlaneMouse, live, currentTool, onMouseDown, onDoubleClick, updateCursor, openCanvasMenu,
    selectedShapes, checkpoint, updateDims: () => updateDimensionInputs(null),
    // Zeichnung, Material, Formen
    isKeepOut, keepHeight: (s: any) => keepValues(s).height, stock: getStock, ownStock, layer: layerForShape, cut: cutForShape,
    bounds: groupBounds, paths: shapeToPaths, isClosed: isClosedShape, modeColor,
    material: () => materialView() || MATERIALS[0], lookOn, place: activePlace, jaws: (pl: any) => placeView(pl, getStock())?.jaws,
    rack: rackParts, fmtLenU,
    // Fräsergebnis und 3D-Körper
    tools: getTools, jobActive: () => machine.job.active, carveScene, carve,
    gcode: async (shapes: any[]) => generateGcodeFull(shapes, { flat: true, preview: true }),
    features: allFeatures, bodyNow, shellBounds, shellMeshes,
    /** Zeichnung mit Griffen, Fang und Vorschau durchsichtig malen (px/py = Rand um die Zeichenfläche) */
    drawSheet: (cv: HTMLCanvasElement, px: number, py: number, W: number, H: number) => {
      const st = app(), bed = bedSizeMm();
      const over = (c: CanvasRenderingContext2D) => {
        c.setTransform(1, 0, 0, 1, px, py);
        drawTwoSided(c); drawSplit(c);
        drawOverlay(c, cv, false);
      };
      // Schalter „Rust“: Rust malt Zeichnung und Überlagerung (sonst wie bisher hier)
      if (!rust2dSheet(canvas, cv, st.shapes, st.selectedShapeIds, st.offsetX + px, st.offsetY + py, st.scale, bed.w, bed.h, over)) {
        const c = cv.getContext("2d")!;
        c.setTransform(1, 0, 0, 1, 0, 0);
        c.clearRect(0, 0, W, H);
        drawEverything(c, cv, st.shapes, st.selectedShapeIds, st.offsetX + px, st.offsetY + py, st.scale, true);
        over(c);
      }
    },
    statusBar: (ctx: CanvasRenderingContext2D, c: HTMLCanvasElement) => drawStatusBar(ctx, c, currentTool()),
  });
}
