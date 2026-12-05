/**
 * ENTWURF IN 3D AUS RUST (Schalter „Rust“; src-ui/d3.rs). Gleiche Aufgaben wie design3dGl.ts, aber Rust zeichnet und
 * rechnet Bett, Rohteil-Block, Wände, Backen und Werkzeug-Reihe selbst aus wenigen Angaben. Fertige Netze (Fräsergebnis,
 * 3D-Körper) gehen gepackt nach Rust; ihre Bilder werden einmal hochgeladen. Nur Anzeige.
 */
import type { Mesh3 } from "./design3dGl";
import type { Cam } from "./design3dMath";
import { MeshLook, lookJson, tileKey, tileOf } from "../view3d/look";

interface RustDesign3d {
  bed(w: number, h: number, t: number, light: boolean): void;
  block(json: string): void;
  walls(json: string): void;
  meshes(layer: string, data: Float32Array, index: Uint32Array, meta: string): void;
  put_texture(key: number, canvas: HTMLCanvasElement): void;
  put_tile?(key: number, canvas: HTMLCanvasElement): void;
  keep_textures(keys: Uint32Array): void;
  sheet(canvas: HTMLCanvasElement, x0: number, y0: number, x1: number, y1: number, z: number): void;
  draw(w: number, h: number, tx: number, ty: number, dist: number, yaw: number, el: number, size: number, r: number, g: number, b: number): void;
  destroy(): void;
  free?(): void;
}

let nextKey = 1;
const texKeys = new WeakMap<HTMLCanvasElement, number>();

export class Design3dRust {
  ok = false;
  private r: RustDesign3d | null = null;
  /** Bilder je Ebene (zum Freigeben, was keine Ebene mehr braucht) */
  private used = new Map<string, number[]>();
  private sent = new Set<number>();
  private tiles = new Set<number>();

  constructor(canvas: HTMLCanvasElement, ui: any) {
    try {
      this.r = new ui.Design3d(canvas) as RustDesign3d;
      this.ok = true;
    } catch (e) {
      console.warn("Rust 3D design view not available:", e);
    }
  }

  bed(w: number, h: number, t: number, light: boolean) { this.r?.bed(w, h, t, light); }
  /** look: Material-Aussehen wie das Fräsergebnis (Kachel wird hier hochgeladen) */
  block(info: { r: number[] | null; t: number; c: number[]; a: number; inner?: number[] | null; look?: MeshLook }) {
    const r = this.r;
    if (!r) return;
    let look: unknown;
    if (info.look && r.put_tile) {
      const k = tileKey(info.look.mat);
      if (!this.tiles.has(k)) { r.put_tile(k, tileOf(info.look.mat)); this.tiles.add(k); }
      look = JSON.parse(lookJson(info.look));
    }
    r.block(JSON.stringify({ ...info, look }));
  }
  walls(info: unknown) { this.r?.walls(JSON.stringify(info)); }

  /** Fertige Netze einer Ebene ("carve", "body") */
  set(layer: string, meshes: Mesh3[]) {
    const r = this.r;
    if (!r) return;
    const parts: Float32Array[] = [], idx: Uint32Array[] = [], meta: unknown[] = [], keys: number[] = [];
    let nv = 0, ni = 0;
    for (const m of meshes) {
      const n = m.data ? m.data.length / 8 : m.pos.length / 3;
      if (!n) continue;
      let data = m.data;
      if (!data) {
        data = new Float32Array(n * 8);
        for (let i = 0; i < n; i++) data.set([m.pos[i * 3], m.pos[i * 3 + 1], m.pos[i * 3 + 2], m.nrm[i * 3] ?? 0, m.nrm[i * 3 + 1] ?? 0, m.nrm[i * 3 + 2] ?? 1, m.uv?.[i * 2] ?? 0, m.uv?.[i * 2 + 1] ?? 0], i * 8);
      }
      let tex: number | undefined;
      if (m.tex) {
        tex = texKeys.get(m.tex);
        if (tex === undefined) { tex = nextKey++; texKeys.set(m.tex, tex); }
        if (!this.sent.has(tex)) { r.put_texture(tex, m.tex); this.sent.add(tex); }
        keys.push(tex);
      }
      let look: unknown;
      if (m.look && r.put_tile) {
        const k = tileKey(m.look.mat);
        if (!this.tiles.has(k)) { r.put_tile(k, tileOf(m.look.mat)); this.tiles.add(k); }
        look = JSON.parse(lookJson(m.look));
      }
      parts.push(data); nv += data.length;
      if (m.index) { idx.push(m.index); ni += m.index.length; }
      meta.push({ n, ni: m.index?.length ?? 0, color: m.color, alpha: m.alpha, lines: !!m.lines, flat: !!m.flat, offset: m.offset, tex, look });
    }
    const all = new Float32Array(nv), ix = new Uint32Array(ni);
    let a = 0, b = 0;
    for (const p of parts) { all.set(p, a); a += p.length; }
    for (const p of idx) { ix.set(p, b); b += p.length; }
    r.meshes(layer, all, ix, JSON.stringify(meta));
    this.used.set(layer, keys);
    const live = new Set([...this.used.values()].flat());
    for (const k of [...this.sent]) if (!live.has(k)) this.sent.delete(k);
    r.keep_textures(new Uint32Array([...live]));
  }

  sheet(src: HTMLCanvasElement, b: { x0: number; y0: number; x1: number; y1: number }, z: number) { this.r?.sheet(src, b.x0, b.y0, b.x1, b.y1, z); }

  draw(w: number, h: number, cam: Cam, size: number, bg: [number, number, number]) {
    this.r?.draw(w, h, cam.tx, cam.ty, cam.dist, cam.yaw, cam.el, size, bg[0], bg[1], bg[2]);
  }

  destroy() {
    try { this.r?.destroy(); this.r?.free?.(); } catch { /* schon weg */ }
    this.r = null;
    this.ok = false;
  }
}
