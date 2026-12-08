/**
 * MAUS-ANBINDUNG DES ARBEITSBEREICHS – nur noch die Hülle. Zoom mit dem Mausrad und das Weiterreichen an die
 * Werkzeuge ist in Rust (src-ui/mousew.rs); hier bleiben die Werkzeug-Funktionen, die es braucht.
 */
import { initTools, onMouseDown, onMouseMove, onMouseUp, onDoubleClick, updateCursor, live } from "./editor/tools";
import { toWorld } from "./editor/editorState";
import { openCanvasMenu } from "./ui/contextMenu";
import { rustUiNow } from "./rustUi";

/** Entwurf in 3D (editor/design3d.ts): rechnet die Maus auf die Zeichen-Ebene um; sein Bild liegt über der Zeichenfläche */
export function setPlaneMouse(fn: ((e: MouseEvent) => { x: number; y: number }) | null, el: HTMLElement | null) {
  rustUiNow()?.set_plane_mouse(fn, el ?? undefined);
}

export function initMouseEngine(canvas: HTMLCanvasElement, state: any, redraw: () => void) {
  rustUiNow()?.mouse_engine_init(canvas, state, redraw,
    { initTools, onMouseDown, onMouseMove, onMouseUp, onDoubleClick, updateCursor, live, toWorld, openCanvasMenu });
}
