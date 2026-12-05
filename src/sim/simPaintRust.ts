/**
 * RASTER, ACHSEN, WERKZEUG UND MESSEN DER SIMULATION AUS RUST (Schalter „Rust“). simView.ts malt diese Dinge wie
 * bisher mit Canvas-Befehlen – hier gegen eine Aufnahme (overlayRec.ts) statt gegen die Fläche des Fensters. Rust
 * (View2d.paint in src-ui/lib.rs, Zeichnen in src-ui/overlay.rs) malt die Aufnahme auf eine eigene Grafikkarten-Fläche.
 * Die Simulation braucht zwei davon: unter den Bahnen bzw. dem Material (Hintergrund, Raster, Achsen, Sperrzonen,
 * Rohteil der Drehachse) und darüber (Hervorhebung, Werkzeug, Messen). Geht Rust nicht, liefert paint() false –
 * dann malt simView.ts wieder selbst. Nur Anzeige.
 */
import { OverlayRec } from "../overlayRec";

interface RustPainter {
  paint(width: number, height: number, dpr: number, bg: string, nums: Float64Array, strs: string): void;
  free?(): void;
}

export class SimPainterRust {
  readonly canvas = document.createElement("canvas");
  private readonly rec = new OverlayRec();
  private v: RustPainter | null = null;
  /** Grafikkarte hat die Fläche verworfen: dann malt simView.ts wieder selbst */
  private lost = false;

  constructor(private ui: any) {
    this.canvas.style.cssText = "position:absolute;left:0;top:0;pointer-events:none;";
    this.canvas.addEventListener("webglcontextlost", e => { e.preventDefault(); this.lost = true; });
  }

  /** neue Aufnahme für dieses Bild */
  begin(): CanvasRenderingContext2D {
    this.rec.reset();
    return this.rec as unknown as CanvasRenderingContext2D;
  }

  /** Aufnahme malen (W×H in CSS-Pixeln wie die Fläche der Simulation); false = Rust geht nicht */
  paint(W: number, H: number): boolean {
    if (this.lost) return false;
    try {
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      const w = Math.max(1, Math.round(W * dpr)), h = Math.max(1, Math.round(H * dpr));
      if (this.canvas.width !== w || this.canvas.height !== h) { this.canvas.width = w; this.canvas.height = h; }
      if (this.canvas.style.width !== W + "px") this.canvas.style.width = W + "px";
      if (this.canvas.style.height !== H + "px") this.canvas.style.height = H + "px";
      this.v ??= new this.ui.View2d(this.canvas) as RustPainter;
      this.v.paint(w, h, dpr, "", new Float64Array(this.rec.nums), this.rec.strs.join("\u0001"));
      return true;
    } catch (e) {
      console.warn("Rust simulation overlay not available:", e);
      return false;
    }
  }

  dispose() {
    try { this.v?.free?.(); } catch { /* schon weg */ }
    this.v = null;
    this.canvas.remove();
  }
}
