/**
 * BOX-GENERATOR – 3D-Ansicht: die fertige Kiste aus den Platten (Lage aus box.ts), drehbar mit der Maus.
 * Die Ansicht selbst ist in Rust (src-ui/box3dv.rs, Flächen in box3d.rs): ziehen = drehen, Rad = zoomen, Doppelklick =
 * zurück. Hier bleibt nur die Hülle, die die Generator-Fenster kennen. Nur Anzeige.
 */
import type { Panel as BoxPanel } from "../box";
import { options } from "./editorState";
import { rustUiNow } from "../rustUi";
import { OverlayRec } from "../overlayRec";

/** alles, was die Ansicht von einer Platte braucht (auch für den Vogelhaus-Generator) */
export type Panel = Pick<BoxPanel, "pts" | "holes" | "at" | "wrap">;

/** Ansicht in einem Canvas: setPanels(...) zeichnet neu */
export class Box3DView {
  private v: any = null;
  constructor(canvas: HTMLCanvasElement) {
    const ui = rustUiNow();
    if (ui) this.v = new ui.Box3dView(canvas, { rust2d: options.rust2d, OverlayRec });
  }
  setPanels(panels: Panel[], t: number, explode: number) { this.v?.set_panels(panels, t, explode); }
  draw() { this.v?.draw(); }
}
