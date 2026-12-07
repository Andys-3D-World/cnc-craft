/**
 * ENTWURF IN 3D AUS RUST (Schalter „Rust“; src-ui/d3.rs). Gleiche Aufgaben wie design3dGl.ts, aber Rust zeichnet und
 * rechnet Bett, Rohteil-Block, Wände, Backen und Werkzeug-Reihe selbst aus wenigen Angaben. Fertige Netze (Fräsergebnis,
 * 3D-Körper) packt src-ui/d3rs.rs und lädt ihre Bilder einmal hoch. Hier bleibt die Hülle. Nur Anzeige.
 */
import type { Mesh3 } from "./design3dGl";
import type { Cam } from "./design3dMath";
import { MeshLook, lookJson, tileKey, tileOf } from "../view3d/look";

const look = { tileKey, tileOf, lookJson };

export class Design3dRust {
  ok = false;
  private r: any = null;

  constructor(canvas: HTMLCanvasElement, ui: any) {
    if (!ui?.D3Rs) return;
    this.r = new ui.D3Rs(canvas);
    this.ok = !!this.r.ok;
  }

  bed(w: number, h: number, t: number, light: boolean) { this.r?.bed(w, h, t, light); }
  /** look: Material-Aussehen wie das Fräsergebnis (Kachel wird in Rust hochgeladen) */
  block(info: { r: number[] | null; t: number; c: number[]; a: number; inner?: number[] | null; look?: MeshLook }) { this.r?.block(info, look); }
  walls(info: unknown) { this.r?.walls(info); }
  /** Fertige Netze einer Ebene ("carve", "body") */
  set(layer: string, meshes: Mesh3[]) { this.r?.set(layer, meshes, look); }
  sheet(src: HTMLCanvasElement, b: { x0: number; y0: number; x1: number; y1: number }, z: number) { this.r?.sheet(src, b, z); }
  draw(w: number, h: number, cam: Cam, size: number, bg: [number, number, number]) { this.r?.draw(w, h, cam, size, bg); }

  destroy() {
    try { this.r?.destroy(); this.r?.free?.(); } catch { /* schon weg */ }
    this.r = null;
    this.ok = false;
  }
}
