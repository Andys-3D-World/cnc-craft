/**
 * FENSTER „BILDGRAVUR“: Gravurtyp wählen, automatisch verbessern, Regler, Rasterverfahren, Linienabstand.
 *
 * Das Fenster selbst ist ein Rust-Teil (src-ui/engw.rs). Gerechnet wird mit denselben Funktionen wie für den G-Code –
 * die Vorschau zeigt genau, was gelasert wird.
 */
import { t } from "../i18n/i18n";
import { layerForShape } from "../laserLayers";
import { NO_ADJUST, ENGRAVE_PRESETS, RASTER_METHODS, CELL_METHODS, presetSettings, autoAdjust, applyAdjust, resample, stats, curveLut, curveIsIdentity } from "./dither";
import { smallStart } from "../rustSmallPaint";
import { loadRustUi } from "../rustUi";
import { imageSizeMm, gridSize, processedAsync, adoptResult, sourceGray } from "./imageShape";

/** Meldungen in die Konsole (wird beim Start gesetzt, main.ts) */
let defaultLog: (s: string) => void = () => {};
export function setEngraveLog(fn: (s: string) => void) { defaultLog = fn; }

/** Fenster öffnen – ein Rust-Teil (src-ui/engw.rs); hier nur die Bild-Funktionen, die das Fenster braucht */
export function openEngraveDialog(shape: any, log: (s: string) => void = defaultLog, onDone: () => void = () => {}) {
  if (shape?.type !== "image" || !shape.img) return;
  void loadRustUi().then(ui => ui!.engrave_open({
    t, log, onDone, shape, sourceGray, imageSizeMm, gridSize, processedAsync, adoptResult, layerForShape, smallStart,
    resample, stats, applyAdjust, autoAdjust, presetSettings, curveLut, curveIsIdentity, NO_ADJUST, ENGRAVE_PRESETS, RASTER_METHODS, CELL_METHODS
  }));
}
