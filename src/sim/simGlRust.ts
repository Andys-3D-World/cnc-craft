/**
 * FRÄSBAHNEN DER SIMULATION AUS RUST (src-ui/simpaths.rs): Rust lädt die Bewegungen einmal hoch und zeichnet sie
 * auf eine eigene Fläche, die simView.ts in sein Bild legt. Geht Rust nicht, liefert render() null – dann zeichnet
 * simView.ts die Bahnen mit dem Canvas.
 */
import type { SimProgram } from "./gcodeParser";

export interface PathView {
  W: number; H: number;
  originX: number; originY: number;
  center: { x: number; y: number; z: number };
  yaw: number; pitch: number; scale: number;
  /** bis hierher gefahren (Bewegungen davor kräftig, danach blass); -1 = noch nicht gestartet */
  cur: number;
  /** Bewegungen [0, cur) gelten als gefahren */
  started: boolean;
  showRapids: boolean;
  depthColors: string[];
  rapidColor: string;
  travelColor: string;
}

interface RustSimPaths {
  upload(x0: Float32Array, y0: Float32Array, z0: Float32Array, x1: Float32Array, y1: Float32Array, z1: Float32Array, ty: Uint8Array, depth: Float32Array): void;
  render(w: number, h: number, ox: number, oy: number, cx: number, cy: number, cz: number, yaw: number, pitch: number, scale: number,
    zLo: number, zHi: number, cur: number, started: boolean, showRapids: boolean, colors: Float32Array, rapid: Float32Array, travel: Float32Array): boolean;
  destroy(): void;
  free?(): void;
}

const rgb = (c: string) => [parseInt(c.slice(1, 3), 16) / 255, parseInt(c.slice(3, 5), 16) / 255, parseInt(c.slice(5, 7), 16) / 255];

export class PathRendererRust {
  readonly canvas = document.createElement("canvas");
  private r: RustSimPaths | null = null;
  private loaded: SimProgram | null = null;
  private loadedN = 0;
  private broken = false;

  constructor(private ui: any) {}

  render(p: SimProgram, v: PathView): HTMLCanvasElement | null {
    if (this.broken) return null;
    try {
      if (!this.r) this.r = new this.ui.SimPaths(this.canvas) as RustSimPaths;
      if (this.loaded !== p || this.loadedN !== p.n) {
        const n = p.n, cut = (a: Float32Array) => a.length === n ? a : a.subarray(0, n);
        const dep = p.rotary?.depth;
        this.r.upload(cut(p.x0), cut(p.y0), cut(p.z0), cut(p.x1), cut(p.y1), cut(p.z1), p.type.length === n ? p.type : p.type.subarray(0, n),
          dep ? cut(dep) : new Float32Array(0));
        this.loaded = p; this.loadedN = n;
      }
      const ok = this.r.render(v.W, v.H, v.originX, v.originY, v.center.x, v.center.y, v.center.z, v.yaw, v.pitch, v.scale,
        p.cutMinZ, p.cutMaxZ, v.cur, v.started, v.showRapids,
        new Float32Array(v.depthColors.flatMap(rgb)), new Float32Array(rgb(v.rapidColor)), new Float32Array(rgb(v.travelColor)));
      return ok ? this.canvas : null;
    } catch (e) {
      console.warn("Rust simulation paths not available:", e);
      this.broken = true;
      return null;
    }
  }

  dispose() {
    try { this.r?.destroy(); this.r?.free?.(); } catch { /* schon weg */ }
    this.r = null; this.loaded = null;
  }
}
