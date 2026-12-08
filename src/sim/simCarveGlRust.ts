/**
 * MATERIAL, WERKZEUG UND MASCHINE DER SIMULATION AUS RUST (src-ui/simmat.rs): Rust hält Höhenraster, Oberflächen-Bild, Netze und zeichnet; je Bild rechnet
 * es Kamera, Drehachse und Werkzeug-Lage selbst. Von hier kommen nur, was das Fenster schon fertig hat: der geänderte
 * Ausschnitt des Rasters und der Fräser (toolMesh); Oberfläche (chunks.rs) und Maschine (machmesh.rs) rechnet Rust selbst.
 * Geht Rust nicht, liefert render() null – dann zeigt simView.ts wieder die Bahnen.
 */
import { PLASMA_CUT, type LiveCarve } from "./simCarve";
import { materialTile, isWoody } from "../materialView";
import { CHUNK, ChunkGrid } from "./carveChunks.ts";
import { cornerRadius, faces, perimeter } from "../rotaryStock";
import { bedMesh, carriageMesh, clampMesh, gantryMesh, rollers, rotaryChuck, rotaryFixed } from "./machineMesh";
import { beamMesh, headMesh } from "./machineMesh";
import type { Material } from "../materialView";
import type { ToolHolder } from "./simCarve";
import type { ToolGeom } from "../toolGraphics";
import { profile } from "../view3d/carveSim";
import { millToolMesh } from "./toolMesh.ts";
import { rustMillMesh } from "../toolRust.ts";

export interface MaterialView {
  W: number; H: number;
  originX: number; originY: number;
  center: { x: number; y: number; z: number };
  yaw: number; pitch: number; scale: number;
  /** Aussehen des Rohteils (materialView.ts) */
  look: Material;
  /** Werkzeug zeigen (Spitze / Fokus bei x, y, z) – null = keins; on = Laser/Plasma an; spin = Fräser dreht sich gerade */
  tool: { x: number; y: number; z: number; kind: "mill" | "laser" | "plasma"; geom: ToolGeom | null; holder: ToolHolder; on: boolean; spin?: boolean } | null;
  /** Maschine drumherum zeigen – null = nur Material und Werkzeug */
  env?: MachineEnv | null;
}
export interface MachineEnv { bedW: number; bedH: number; zones: { pts: { x: number; y: number }[]; height: number }[]; rollerDia: number | null }


// Laserkopf, Plasma-Brenner und Strahl stehen in machineMesh.ts (Zwilling in Rust: src-ui/machmesh.rs)

/**
 * Fräser mit Nuten, Schaft, Spannmutter und Spindel; der Umriss ist derselbe, mit dem gefräst wird.
 * In der App rechnet Rust (toolmesh.rs) – bis die Antwort da ist, fehlt der Fräser für einen Augenblick, dann ruft
 * es `ready`. Im Browser rechnet toolMesh.ts sofort.
 */
export function toolMesh(tl: ToolGeom | null, hd: ToolHolder, ready: () => void): { solid: Float32Array; ghost: Float32Array } {
  const f = profile(tl), R = hd.R;
  const outline: [number, number][] = [];
  for (let k = 0; k <= 14; k++) {
    const r = (k / 14) * R, z = f(r);
    outline.push([r, Number.isFinite(z) ? Math.min(z, hd.fluteLen) : 0]);
  }
  outline.push([R, hd.fluteLen]);
  const fast = rustMillMesh(tl, hd, outline, ready);
  if (fast === "wait") return { solid: new Float32Array(0), ghost: new Float32Array(0) };
  return fast ?? millToolMesh(tl, hd, outline);
}

interface RustSimMaterial {
  heights(nx: number, ny: number, h: Float32Array, full: boolean, i0: number, j0: number, i1: number, j1: number): void;
  look(tile: HTMLCanvasElement): void;
  index_alloc(total: number): void;
  index_put(start: number, data: Uint32Array, n: number): void;
  /** Kacheln der Oberfläche in Rust (chunks.rs) aus der eigenen Kopie der Höhen; Antwort: Zeichen-Abschnitte */
  surface?(wrap: boolean, simplify: boolean, floor: number, all: boolean, touched: Uint32Array): Uint32Array;
  tool_mesh(data: Float32Array, solid: number, ghost: number, beam: number): void;
  env_mesh(data: Float32Array, parts: string): void;
  render(frame: string, ranges: Uint32Array): boolean;
  destroy(): void;
  free?(): void;
}

const KIND = { mill: 0, laser: 1, plasma: 2 } as const;
const rgb = (x: number[]) => [x[0] / 255, x[1] / 255, x[2] / 255];

export class MaterialRendererRust {
  readonly canvas = document.createElement("canvas");
  /** wird gerufen, wenn ein später geliefertes Werkzeug-Bild da ist: bitte neu zeichnen */
  onReady: (() => void) | null = null;
  private r: RustSimMaterial | null = null;
  private broken = false;
  private texFor: LiveCarve | null = null;
  private lookId = "";
  private chunks: ChunkGrid | null = null;
  private chunksFor: LiveCarve | null = null;
  private readonly scratch = new Uint32Array(CHUNK * CHUNK * 6);
  private readonly pending = new Set<number>();
  private meshKey: unknown = null;
  private envKey = "";

  constructor(private ui: any) {}

  /** Laserkopf / Brenner: aus Rust (machmesh.rs: zwei Eckenzahlen, dann die Netze), sonst TypeScript */
  private head(kind: "laser" | "plasma"): { solid: Float32Array; ghost: Float32Array } {
    const m: Float32Array | undefined = this.ui.machine_part?.("head", JSON.stringify({ kind }));
    if (!m || m.length < 2) return headMesh(kind);
    const a = 2 + m[0] * 10, b = a + m[1] * 10;
    return { solid: m.subarray(2, a), ghost: m.subarray(a, b) };
  }

  /** Höhenraster: beim ersten Mal ganz, danach nur den geänderten Ausschnitt */
  private heights(r: RustSimMaterial, c: LiveCarve) {
    if (this.texFor !== c) {
      r.heights(c.nx, c.ny, c.h, true, 0, 0, 0, 0);
      this.texFor = c;
      c.dirty = null;
      return;
    }
    const d = c.dirty;
    if (!d) return;
    r.heights(c.nx, c.ny, c.h, false, d[0], d[1], d[2], d[3]);
    c.dirty = null;
  }

  /** Nummernliste der Oberfläche: neu gebaut wird nur, was der Fräser berührt hat  */
  private surface(r: RustSimMaterial, c: LiveCarve): Uint32Array {
    // Rust rechnet die Kacheln selbst (chunks.rs); hier nur sagen, welche der Fräser berührt hat
    if (r.surface) {
      const all = c.allTouched || this.chunksFor !== c;
      const ranges = r.surface(!!c.cyl, !c.cyl, c.kind === "mill" ? -c.T : -Infinity, all, all ? new Uint32Array(0) : Uint32Array.from(c.chunkTouched));
      this.chunksFor = c;
      c.allTouched = false;
      c.chunkTouched.clear();
      return ranges;
    }
    if (this.chunksFor !== c || !this.chunks) {
      this.chunks = new ChunkGrid(c.nx, c.ny, !!c.cyl, !c.cyl, c.kind === "mill" ? -c.T : -Infinity);
      this.chunksFor = c;
      c.allTouched = true;
      r.index_alloc(this.chunks.total);
    }
    const G = this.chunks;
    const put = (k: number) => {
      const n = G.build(k, c.h, this.scratch);
      if (n) r.index_put(G.start[k], this.scratch, n);
    };
    if (c.allTouched) {
      for (let k = 0; k < G.count.length; k++) put(k);
    } else {
      for (const key of c.chunkTouched) {
        const ci = key & 65535, cj = key >>> 16;
        for (let b = Math.max(0, cj - 1); b <= Math.min(G.ncy - 1, cj + 1); b++)
          for (let a = Math.max(0, ci - 1); a <= Math.min(G.ncx - 1, ci + 1); a++) this.pending.add(b * G.ncx + a);
      }
      for (const k of this.pending) put(k);
      this.pending.clear();
    }
    c.allTouched = false;
    c.chunkTouched.clear();
    return Uint32Array.from(G.ranges());
  }

  render(c: LiveCarve, v: MaterialView): HTMLCanvasElement | null {
    if (this.broken) return null;
    try {
      const r = this.r ??= new this.ui.SimMaterial(this.canvas, (window.devicePixelRatio || 1) < 1.5) as RustSimMaterial;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      if (this.canvas.style.width !== v.W + "px") this.canvas.style.width = v.W + "px";
      if (this.canvas.style.height !== v.H + "px") this.canvas.style.height = v.H + "px";
      this.heights(r, c);
      const m = v.look;
      if (this.lookId !== m.id) { r.look(materialTile(m)); this.lookId = m.id; }
      const ranges = this.surface(r, c);

      // Werkzeug-Netz (nur wenn sich das Werkzeug geändert hat)
      const tool = v.tool;
      if (tool) {
        const tk = tool.kind, key = tk === "mill" ? tool.holder : tk;
        if (this.meshKey !== key) {
          const ms = tk === "mill" ? toolMesh(tool.geom, tool.holder, () => { this.meshKey = null; this.onReady?.(); }) : this.head(tk);
          const beam = tk === "mill" ? new Float32Array(0) : this.ui.machine_part ? this.ui.machine_part("beam", JSON.stringify({ kind: tk })) as Float32Array : beamMesh(tk);
          const all = new Float32Array(ms.solid.length + ms.ghost.length + beam.length);
          all.set(ms.solid); all.set(ms.ghost, ms.solid.length); all.set(beam, ms.solid.length + ms.ghost.length);
          r.tool_mesh(all, ms.solid.length / 10, ms.ghost.length / 10, beam.length / 10);
          this.meshKey = key;
        }
      }

      // Maschine drumherum: einmal bauen, danach nur verschieben
      const e = v.env ?? null;
      if (e) {
        const head = tool && tool.kind === "mill" ? tool.holder.stickout + tool.holder.holderH : c.kind === "plasma" ? 60 : 40;
        const key = JSON.stringify([c.kind, c.T, c.x0, c.nx, c.cell, c.y0, c.ny, !!c.cyl, c.cyl?.R, c.cyl?.alongY, c.cyl?.stock, e, Math.round(head)]);
        if (key !== this.envKey) {
          const parts: Record<string, Float32Array> = {};
          // Netze aus Rust (src-ui/machmesh.rs, Zwilling von machineMesh.ts); ältere Rust-Fassung: TypeScript
          const rs: ((name: string, spec: object) => Float32Array) | null = this.ui.machine_part
            ? (name, spec) => this.ui.machine_part(name, JSON.stringify(spec)) : null;
          if (c.cyl) {
            const R = c.cyl.R, C = cornerRadius(c.cyl.stock), x0 = c.x0, x1 = c.x0 + c.nx * c.cell;
            if (e.rollerDia) parts.fixed = rs ? rs("rollers", { x0, x1, r: R, dia: e.rollerDia }) : rollers(x0, x1, R, e.rollerDia);
            else {
              parts.chuck = rs ? rs("chuck", { x0, r: C }) : rotaryChuck(x0, C);
              parts.fixed = rs ? rs("fixed", { x0, x1, r: C }) : rotaryFixed(x0, x1, C);
            }
          } else {
            const spec = { kind: c.kind, w: e.bedW, h: e.bedH, t: c.T, head, zones: e.zones };
            parts.bed = rs ? rs("bed", spec) : bedMesh(c.kind, e.bedW, e.bedH, c.T);
            parts.clamps = rs ? rs("clamps", spec) : clampMesh(e.zones, c.T);
            parts.gantry = rs ? rs("gantry", spec) : gantryMesh(c.kind, e.bedW, c.T, head);
            parts.carriage = rs ? rs("carriage", spec) : carriageMesh(c.kind, head);
          }
          let n = 0;
          for (const p of Object.values(parts)) n += p.length;
          const all = new Float32Array(n), at: Record<string, [number, number]> = {};
          n = 0;
          for (const [k, p] of Object.entries(parts)) { all.set(p, n); at[k] = [n / 10, p.length / 10]; n += p.length; }
          r.env_mesh(all, JSON.stringify(at));
          this.envKey = key;
        }
      }

      let cyl = null;
      if (c.cyl) {
        const st = c.cyl.stock, fs = faces(st), per = perimeter(st);
        cyl = {
          r: c.cyl.R, along_y: !!c.cyl.alongY, body: fs.length ? 2 : 1, per,
          rev: st.shape === "cone" ? [st.d0 / 2, st.d1 / 2, st.coneLen, per / (2 * Math.PI)] : [c.cyl.R, c.cyl.R, 1, c.cyl.R],
          faces: fs.flatMap(f => [f.start, f.end, f.apothem, (f.angle * Math.PI) / 180])
        };
      }
      const frame = {
        w: v.W, h: v.H, dpr, ox: v.originX, oy: v.originY, center: [v.center.x, v.center.y, v.center.z],
        yaw: v.yaw, pitch: v.pitch, scale: v.scale,
        nx: c.nx, ny: c.ny, x0: c.x0, y0: c.y0, cell: c.cell, t: c.T, kind: KIND[c.kind],
        cut: c.kind === "plasma" ? PLASMA_CUT * 0.99 : c.cutDose, cyl, spin_now: c.spinNow,
        look: {
          base: rgb(m.base), core: rgb(m.core ?? m.base), burn: rgb(m.burn), layers: rgb(m.layers ?? m.base),
          ply: m.kind === "plywood" ? 1.5 : 0, darken: m.core && !isWoody(m) ? 0.15 : 1, gloss: m.gloss ?? 0
        },
        tool: tool ? { x: tool.x, y: tool.y, z: tool.z, kind: KIND[tool.kind], on: !!tool.on, spin: !!tool.spin } : null,
        env: !!e, now: performance.now()
      };
      return r.render(JSON.stringify(frame), ranges) ? this.canvas : null;
    } catch (err) {
      console.warn("Rust material view not available:", err);
      this.broken = true;
      return null;
    }
  }

  dispose() {
    try { this.r?.destroy(); this.r?.free?.(); } catch { /* schon weg */ }
    this.r = null; this.texFor = null; this.lookId = ""; this.chunks = null; this.chunksFor = null; this.meshKey = null; this.envKey = "";
  }
}
