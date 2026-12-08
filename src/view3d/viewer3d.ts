/**
 * KLEINER 3D-BETRACHTER (WebGL, ohne Zusatz-Bibliothek)
 *
 * Zeigt Dreiecks-Netze mit Bild (Material-Oberfläche mit Gravur) oder Farbe, Licht von schräg oben.
 * Maus: links ziehen = frei drehen (alle Richtungen, auch über Kopf), rechts ziehen oder Shift+links = verschieben,
 * Rad = Zoom, Doppelklick = Ansicht zurücksetzen. Welt: x rechts, y nach hinten, z nach oben (mm).
 * Netze, Umriss, Kamera-Rechnung und Bild macht Rust (src-ui/viewer3d.rs); Maus und Kamera-Werte bleiben hier. Ohne Rust
 * bleibt die Fläche leer (ok = false) – die frühere Zeichnung in TypeScript gibt es nicht mehr.
 */
import { rustUiNow } from "../rustUi";
import { MeshLook, lookJson, tileKey, tileOf } from "./look";

interface RustViewer {
  clear(): void;
  texture(id: number, src: HTMLCanvasElement): void;
  add(data: Float32Array, pos: Float64Array, nrm: Float32Array, uv: Float32Array, index: Uint32Array, tex: number,
    color: Float32Array, off: Float64Array, lines: boolean): Float64Array;
  place(i: number, hasOff: boolean, x: number, y: number, z: number, hasRot: boolean, rot: number): void;
  replace(i: number, data: Float32Array, index: Uint32Array): void;
  tile?(id: number, src: HTMLCanvasElement): void;
  look?(i: number, json: string): void;
  draw(w: number, h: number, yaw: number, pitch: number, dist: number, panX: number, panY: number, cx: number, cy: number, cz: number, radius: number): void;
  destroy(): void;
  free?(): void;
}
const NONE = new Float32Array(0), NO_POS = new Float64Array(0), NO_INDEX = new Uint32Array(0);

export interface Mesh {
  pos: number[];          // x,y,z je Ecke
  nrm: number[];          // Normale je Ecke
  uv?: number[];          // Bild-Koordinaten je Ecke (nur mit Bild)
  tex?: HTMLCanvasElement;
  color?: [number, number, number];
  /** große Netze (Fräsergebnis): fertige Eckpunkte (je 8 Werte: Lage, Normale, Bild) + Nummernliste statt pos/nrm/uv */
  data?: Float32Array;
  index?: Uint32Array;
  offset?: [number, number, number]; // Verschiebung beim Zeichnen (z. B. Teile herausheben)
  lines?: boolean;        // Linien statt Dreiecke (ohne Licht)
  ghost?: boolean;        // zählt nicht für Bildausschnitt und Mitte
  /** Material-Aussehen aus Rust (look.ts); ohne zeigt das Netz color bzw. tex */
  look?: MeshLook;
}

export class Viewer3D {
  private center = [0, 0, 0];
  private radius = 100;
  yaw = -0.5; pitch = -1.0; dist = 300; panX = 0; panY = 0;
  spin = false;
  private raf = 0;
  private alive = true;
  private version = 0;
  private drawn = "";
  ok = true;
  /** Rust zeichnet (null = Rust nicht da: Fläche bleibt leer) */
  private r: RustViewer | null = null;

  constructor(private canvas: HTMLCanvasElement) {
    const rui = rustUiNow();
    if (rui?.Viewer3dGl) {
      try { this.r = new rui.Viewer3dGl(canvas) as RustViewer; } catch (e) { console.warn("Rust 3D viewer not available:", e); this.r = null; }
    }
    if (!this.r) { this.ok = false; return; }
    this.mouse();
    this.startLoop();
  }

  private startLoop() {
    const loop = () => {
      if (!this.alive) return;
      if (this.spin) this.yaw += 0.006;
      // nur zeichnen, wenn sich etwas geändert hat: steht das Bild, hat die Grafikkarte Ruhe
      const key = `${this.yaw}|${this.pitch}|${this.dist}|${this.panX}|${this.panY}|${this.canvas.clientWidth}|${this.canvas.clientHeight}|${window.devicePixelRatio}|${this.version}`;
      if (key !== this.drawn) { this.drawn = key; this.draw(); }
      this.raf = requestAnimationFrame(loop);
    };
    this.raf = requestAnimationFrame(loop);
  }

  /** Szene setzen; keepView = Kamera nicht zurücksetzen */
  setMeshes(list: Mesh[], keepView = false) {
    if (this.r) this.setMeshesRust(this.r, list, keepView);
  }

  /** Rust packt die Ecken, misst den Umriss und lädt alles hoch; hier nur der Bildausschnitt */
  private setMeshesRust(r: RustViewer, list: Mesh[], keepView: boolean) {
    this.version++;
    r.clear();
    this.meshCount = 0;
    const texIds = new Map<HTMLCanvasElement, number>();
    const tiles = new Set<number>();
    let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity;
    for (const m of list) {
      let tex = -1;
      if (m.tex) {
        tex = texIds.get(m.tex) ?? texIds.size;
        if (!texIds.has(m.tex)) { texIds.set(m.tex, tex); r.texture(tex, m.tex); }
      }
      const o = m.offset || [0, 0, 0];
      const b = r.add(m.data ?? NONE, m.data ? NO_POS : Float64Array.from(m.pos), m.data ? NONE : Float32Array.from(m.nrm),
        m.data || !m.uv ? NONE : Float32Array.from(m.uv), m.index ?? NO_INDEX, tex, Float32Array.from(m.color || [0.7, 0.7, 0.7]),
        Float64Array.from(o), !!m.lines);
      if (b.length !== 6) continue;
      if (m.look && r.look && r.tile) {
        const k = tileKey(m.look.mat);
        if (!tiles.has(k)) { r.tile(k, tileOf(m.look.mat)); tiles.add(k); }
        r.look(this.meshCount, lookJson(m.look));
      }
      this.meshCount++;
      if (m.ghost) continue;
      x0 = Math.min(x0, b[0]); y0 = Math.min(y0, b[1]); z0 = Math.min(z0, b[2]);
      x1 = Math.max(x1, b[3]); y1 = Math.max(y1, b[4]); z1 = Math.max(z1, b[5]);
    }
    if (!keepView && isFinite(x0)) {
      this.center = [(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2];
      this.radius = Math.max(10, Math.hypot(x1 - x0, y1 - y0, z1 - z0) / 2);
      this.reset();
    }
  }
  /** Zahl der Netze (für place/replace) */
  private meshCount = 0;

  /** Netz an der Stelle i verschieben oder um die x-Achse drehen */
  place(i: number, off: [number, number, number] | null, rot?: number) {
    if (!this.r || i < 0 || i >= this.meshCount) return;
    this.r.place(i, !!off, off?.[0] ?? 0, off?.[1] ?? 0, off?.[2] ?? 0, rot !== undefined, rot ?? 0);
    this.version++;
  }
  /** Netz an der Stelle i durch neue Eckpunkte ersetzen (Farbe und Lage bleiben) */
  replace(i: number, data: Float32Array, index: Uint32Array) {
    if (!this.r || i < 0 || i >= this.meshCount) return;
    this.r.replace(i, data, index);
    this.version++;
  }
  /** Bildausschnitt fest vorgeben */
  frame(center: [number, number, number], radius: number) { this.center = center; this.radius = Math.max(10, radius); }

  reset() { this.yaw = -0.5; this.pitch = -1.0; this.dist = this.radius * 2.6; this.panX = 0; this.panY = 0; }

  private draw() {
    const c = this.canvas;
    if (!this.r) return;
    const dpr = window.devicePixelRatio || 1;
    const W = Math.max(1, Math.round(c.clientWidth * dpr)), H = Math.max(1, Math.round(c.clientHeight * dpr));
    if (c.width !== W || c.height !== H) { c.width = W; c.height = H; }
    this.r.draw(W, H, this.yaw, this.pitch, this.dist, this.panX, this.panY, this.center[0], this.center[1], this.center[2], this.radius);
  }

  private cleanup = () => {};
  private mouse() {
    const c = this.canvas;
    let mode: "rot" | "pan" | null = null, lx = 0, ly = 0;
    c.addEventListener("contextmenu", e => e.preventDefault());
    c.addEventListener("mousedown", e => {
      mode = e.button === 0 && !e.shiftKey ? "rot" : "pan";
      lx = e.clientX; ly = e.clientY;
      c.style.cursor = "grabbing";
    });
    const move = (e: MouseEvent) => {
      if (!mode) return;
      const dx = e.clientX - lx, dy = e.clientY - ly;
      lx = e.clientX; ly = e.clientY;
      if (mode === "rot") { this.yaw += dx * 0.008; this.pitch += dy * 0.008; }
      else { const k = (this.dist / Math.max(200, c.clientHeight)) * 1.1; this.panX += dx * k; this.panY -= dy * k; }
    };
    const up = () => { mode = null; c.style.cursor = "grab"; };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    this.cleanup = () => { window.removeEventListener("mousemove", move); window.removeEventListener("mouseup", up); };
    c.addEventListener("wheel", e => {
      e.preventDefault();
      this.dist = Math.min(this.radius * 12, Math.max(this.radius * 0.35, this.dist * Math.exp(e.deltaY * 0.0012)));
    }, { passive: false });
    c.addEventListener("dblclick", () => this.reset());
  }

  destroy() {
    this.alive = false;
    cancelAnimationFrame(this.raf);
    this.cleanup();
    if (!this.r) return;
    try { this.r.destroy(); this.r.free?.(); } catch { /* schon weg */ }
    this.r = null;
    // Grafik gleich freigeben (die Mac-App hält nur wenige Flächen mit Grafik)
    (this.canvas.getContext("webgl2") as WebGL2RenderingContext | null)?.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
