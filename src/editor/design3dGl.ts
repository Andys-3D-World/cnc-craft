/**
 * ENTWURF IN 3D: kleine WebGL-Ausgabe (Netze mit Farbe oder Bild, durchsichtige Netze zuletzt, Linien) – der Ersatz, wenn
 * design3dRust.ts nicht startet. Gezeichnet wird in Rust (src-ui/d3gl1.rs); hier bleibt die Hülle mit derselben Schnittstelle.
 */
import type { Mesh } from "../view3d/viewer3d";
import { rustUiNow } from "../rustUi";

/** Kamera der Ansicht „Entwurf in 3D“ (gerechnet in src-ui/d3w.rs): Zielpunkt, Abstand, Drehung, Höhe über der Ebene */
export interface Cam { tx: number; ty: number; dist: number; yaw: number; el: number }
export type M4 = Float32Array;

export interface Mesh3 extends Mesh { alpha?: number; flat?: boolean }

export class Design3dGl {
  ok = false;
  private v: any = null;
  constructor(canvas: HTMLCanvasElement) {
    const ui = rustUiNow();
    if (!ui?.D3Gl1) return;
    this.v = new ui.D3Gl1(canvas);
    this.ok = !!this.v.ok;
  }
  /** Eine Ebene der Szene ersetzen (z. B. "block", "walls", "bed") */
  set(layer: string, meshes: Mesh3[]) { this.v?.set(layer, meshes); }
  /** Die Zeichnung als durchsichtiges Bild auf der Oberseite (z); b = Bereich in mm */
  sheet(src: HTMLCanvasElement, b: { x0: number; y0: number; x1: number; y1: number }, z: number) { this.v?.sheet(src, b, z); }
  draw(w: number, h: number, mvp: M4, bg: [number, number, number]) { this.v?.draw(w, h, mvp, bg); }
  destroy() { this.v?.destroy(); }
}
