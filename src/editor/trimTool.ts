/**
 * TRIM-WERKZEUG: der Maus-Teil liegt in Rust (src-ui/trimtool.rs), gerechnet wird wie bisher in trim.ts / trim.rs.
 * Begrenzt wird durch die Auswahl, wenn etwas ausgewählt ist, sonst durch alle Formen auf dem Bett.
 * Unter der Maus erscheint gelb, was wegfällt. Hier bleiben die Konsolen-Meldung und die Vorschau für die Überlagerung.
 */
import { app } from "./editorState";
import { hitTest } from "./selection";
import { intersections, nearestStation, pathLength, remainingSpans, slicePath, trimSpan, trimTargetPath, piecesFromSpans } from "./trim";
import { readInRust } from "../importers/importRust";
import { Pt, shapeToPaths } from "../shapeTransform";
import { t } from "../i18n/i18n";
import { rustUiNow } from "../rustUi";

let log: (s: string) => void = () => {};
export function setTrimLog(fn: (s: string) => void) { log = fn; }
/** Meldung in die Konsole, auch für die anderen Zeichenwerkzeuge in tools.ts */
export const toolLog = (s: string) => log(s);

export const trimHover = { removed: null as Pt[] | null };

function host() {
  return {
    app, hitTest, intersections, nearestStation, pathLength, remainingSpans, slicePath, trimSpan, trimTargetPath, piecesFromSpans,
    readInRust, shapeToPaths, t, toolLog, trimHover
  };
}

export function trimMouseMove(world: Pt) { rustUiNow()?.trim_mouse_move(host(), world); }

/** true = es wurde etwas geändert */
export function trimClick(world: Pt): Promise<boolean> { return rustUiNow()?.trim_click(host(), world) ?? Promise.resolve(false); }
