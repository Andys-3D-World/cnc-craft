/**
 * KLEINER 3D-BETRACHTER (WebGL, ohne Zusatz-Bibliothek)
 *
 * Zeigt Dreiecks-Netze mit Bild (Material-Oberfläche mit Gravur) oder Farbe, Licht von schräg oben.
 * Maus: links ziehen = frei drehen (alle Richtungen, auch über Kopf), rechts ziehen oder Shift+links = verschieben,
 * Rad = Zoom, Doppelklick = Ansicht zurücksetzen. Welt: x rechts, y nach hinten, z nach oben (mm).
 * Schalter „Rust“: Netze, Umriss, Kamera-Rechnung und Bild macht Rust (src-ui/viewer3d.rs); Maus und Kamera-Werte bleiben
 * hier. Geht Rust nicht, zeichnet diese Datei wie bisher selbst.
 */
import { options } from "../editor/editorState";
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
  /** Material-Aussehen aus Rust (look.ts); ohne Rust zeigt das Netz color bzw. tex */
  look?: MeshLook;
}

type M4 = Float32Array;
const ident = (): M4 => { const m = new Float32Array(16); m[0] = m[5] = m[10] = m[15] = 1; return m; };
function mul(a: M4, b: M4): M4 {
  const o = new Float32Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
    let s = 0;
    for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k];
    o[c * 4 + r] = s;
  }
  return o;
}
const trans = (x: number, y: number, z: number): M4 => { const m = ident(); m[12] = x; m[13] = y; m[14] = z; return m; };
const rotX = (a: number): M4 => { const m = ident(), c = Math.cos(a), s = Math.sin(a); m[5] = c; m[6] = s; m[9] = -s; m[10] = c; return m; };
const rotZ = (a: number): M4 => { const m = ident(), c = Math.cos(a), s = Math.sin(a); m[0] = c; m[1] = s; m[4] = -s; m[5] = c; return m; };
function persp(fov: number, asp: number, near: number, far: number): M4 {
  const f = 1 / Math.tan(fov / 2), m = new Float32Array(16);
  m[0] = f / asp; m[5] = f; m[10] = (far + near) / (near - far); m[11] = -1; m[14] = (2 * far * near) / (near - far);
  return m;
}

const VS = `
attribute vec3 aPos; attribute vec3 aNrm; attribute vec2 aUv;
uniform mat4 uMvp; uniform vec3 uOff; uniform vec2 uRot;
varying vec3 vN; varying vec2 vUv;
vec3 turn(vec3 p) { return vec3(p.x, p.y * uRot.x - p.z * uRot.y, p.y * uRot.y + p.z * uRot.x); }
void main() { vN = turn(aNrm); vUv = aUv; gl_Position = uMvp * vec4(turn(aPos) + uOff, 1.0); }`;
const FS = `
precision mediump float;
varying vec3 vN; varying vec2 vUv;
uniform sampler2D uTex; uniform bool uUseTex; uniform bool uFlat; uniform vec3 uColor; uniform vec3 uLight;
void main() {
  vec3 base = uUseTex ? texture2D(uTex, vUv).rgb : uColor;
  if (uFlat) { gl_FragColor = vec4(base, 1.0); return; }
  vec3 n = normalize(vN);
  float d = abs(dot(n, uLight));                 // beidseitig beleuchtet
  float rim = 0.12 * abs(dot(n, vec3(-0.4, 0.6, 0.2)));
  gl_FragColor = vec4(base * (0.42 + 0.62 * d + rim), 1.0);
}`;

interface GpuMesh { buf: WebGLBuffer; ibuf: WebGLBuffer | null; count: number; tex: WebGLTexture | null; color: [number, number, number]; off: [number, number, number]; rot: number; lines: boolean }

export class Viewer3D {
  private gl: WebGLRenderingContext;
  private prog: WebGLProgram;
  private meshes: GpuMesh[] = [];
  private center = [0, 0, 0];
  private radius = 100;
  yaw = -0.5; pitch = -1.0; dist = 300; panX = 0; panY = 0;
  spin = false;
  private raf = 0;
  private alive = true;
  private version = 0;
  private drawn = "";
  ok = true;
  /** Schalter „Rust“: Rust zeichnet (null = bisheriger Weg) */
  private r: RustViewer | null = null;

  constructor(private canvas: HTMLCanvasElement) {
    const rui = options.rust2d ? rustUiNow() : null;
    if (rui?.Viewer3dGl) {
      try { this.r = new rui.Viewer3dGl(canvas) as RustViewer; } catch (e) { console.warn("Rust 3D viewer not available:", e); this.r = null; }
    }
    if (this.r) { this.gl = null as any; this.prog = null as any; this.mouse(); this.startLoop(); return; }
    const gl = canvas.getContext("webgl", { antialias: true });
    if (!gl) { this.ok = false; this.gl = null as any; this.prog = null as any; return; }
    this.gl = gl;
    gl.getExtension("OES_element_index_uint");   // Nummernliste für große Netze
    const sh = (type: number, src: string) => { const s = gl.createShader(type)!; gl.shaderSource(s, src); gl.compileShader(s); return s; };
    const p = gl.createProgram()!;
    gl.attachShader(p, sh(gl.VERTEX_SHADER, VS));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) { this.ok = false; }
    this.prog = p;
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
    if (this.r) { this.setMeshesRust(this.r, list, keepView); return; }
    const gl = this.gl;
    if (!this.ok) return;
    this.version++;
    for (const m of this.meshes) { gl.deleteBuffer(m.buf); if (m.ibuf) gl.deleteBuffer(m.ibuf); }
    for (const t of new Set(this.meshes.map(m => m.tex))) if (t) gl.deleteTexture(t);
    this.meshes = [];
    let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity;
    const texCache = new Map<HTMLCanvasElement, WebGLTexture>();
    for (const m of list) {
      const n = m.data ? m.data.length / 8 : m.pos.length / 3;
      if (!n) continue;
      const o = m.offset || [0, 0, 0], bx = m.ghost ? null : 1;
      const data = m.data ?? new Float32Array(n * 8);
      if (m.data && bx) {
        for (let i = 0; i < m.data.length; i += 8) {
          x0 = Math.min(x0, m.data[i] + o[0]); x1 = Math.max(x1, m.data[i] + o[0]);
          y0 = Math.min(y0, m.data[i + 1] + o[1]); y1 = Math.max(y1, m.data[i + 1] + o[1]);
          z0 = Math.min(z0, m.data[i + 2] + o[2]); z1 = Math.max(z1, m.data[i + 2] + o[2]);
        }
      } else if (!m.data) for (let i = 0; i < n; i++) {
        data.set([m.pos[i * 3], m.pos[i * 3 + 1], m.pos[i * 3 + 2], m.nrm[i * 3], m.nrm[i * 3 + 1], m.nrm[i * 3 + 2], m.uv?.[i * 2] ?? 0, m.uv?.[i * 2 + 1] ?? 0], i * 8);
        if (!bx) continue;
        x0 = Math.min(x0, m.pos[i * 3] + o[0]); x1 = Math.max(x1, m.pos[i * 3] + o[0]);
        y0 = Math.min(y0, m.pos[i * 3 + 1] + o[1]); y1 = Math.max(y1, m.pos[i * 3 + 1] + o[1]);
        z0 = Math.min(z0, m.pos[i * 3 + 2] + o[2]); z1 = Math.max(z1, m.pos[i * 3 + 2] + o[2]);
      }
      const buf = gl.createBuffer()!;
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
      let tex: WebGLTexture | null = null;
      if (m.tex) {
        tex = texCache.get(m.tex) || null;
        if (!tex) {
          tex = gl.createTexture()!;
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, m.tex);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
          texCache.set(m.tex, tex);
        }
      }
      let ibuf: WebGLBuffer | null = null;
      if (m.index) {
        ibuf = gl.createBuffer()!;
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibuf);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, m.index, gl.STATIC_DRAW);
      }
      this.meshes.push({ buf, ibuf, count: m.index ? m.index.length : n, tex, color: m.color || [0.7, 0.7, 0.7], off: [o[0], o[1], o[2]], rot: 0, lines: !!m.lines });
    }
    if (!keepView && isFinite(x0)) {
      this.center = [(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2];
      this.radius = Math.max(10, Math.hypot(x1 - x0, y1 - y0, z1 - z0) / 2);
      this.reset();
    }
  }

  /** Schalter „Rust“: Rust packt die Ecken, misst den Umriss und lädt alles hoch; hier nur der Bildausschnitt */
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
  /** Zahl der Netze bei Rust (für place/replace wie this.meshes) */
  private meshCount = 0;

  /** Netz an der Stelle i verschieben oder um die x-Achse drehen */
  place(i: number, off: [number, number, number] | null, rot?: number) {
    if (this.r) {
      if (i < 0 || i >= this.meshCount) return;
      this.r.place(i, !!off, off?.[0] ?? 0, off?.[1] ?? 0, off?.[2] ?? 0, rot !== undefined, rot ?? 0);
      this.version++;
      return;
    }
    const m = this.meshes[i];
    if (!m) return;
    if (off) m.off = off;
    if (rot !== undefined) m.rot = rot;
    this.version++;
  }
  /** Netz an der Stelle i durch neue Eckpunkte ersetzen (Farbe und Lage bleiben) */
  replace(i: number, data: Float32Array, index: Uint32Array) {
    if (this.r) {
      if (i < 0 || i >= this.meshCount) return;
      this.r.replace(i, data, index);
      this.version++;
      return;
    }
    const m = this.meshes[i], gl = this.gl;
    if (!m || !this.ok) return;
    gl.bindBuffer(gl.ARRAY_BUFFER, m.buf);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.DYNAMIC_DRAW);
    m.ibuf ??= gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, m.ibuf);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, index, gl.DYNAMIC_DRAW);
    m.count = index.length;
    this.version++;
  }
  /** Bildausschnitt fest vorgeben */
  frame(center: [number, number, number], radius: number) { this.center = center; this.radius = Math.max(10, radius); }

  reset() { this.yaw = -0.5; this.pitch = -1.0; this.dist = this.radius * 2.6; this.panX = 0; this.panY = 0; }

  private draw() {
    const gl = this.gl, c = this.canvas;
    if (!this.ok) return;
    const dpr = window.devicePixelRatio || 1;
    const W = Math.max(1, Math.round(c.clientWidth * dpr)), H = Math.max(1, Math.round(c.clientHeight * dpr));
    if (c.width !== W || c.height !== H) { c.width = W; c.height = H; }
    if (this.r) {
      this.r.draw(W, H, this.yaw, this.pitch, this.dist, this.panX, this.panY, this.center[0], this.center[1], this.center[2], this.radius);
      return;
    }
    gl.viewport(0, 0, W, H);
    gl.clearColor(0.06, 0.055, 0.085, 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    gl.useProgram(this.prog);
    const view = mul(trans(this.panX, this.panY, -this.dist), mul(rotX(this.pitch), mul(rotZ(this.yaw), trans(-this.center[0], -this.center[1], -this.center[2]))));
    const proj = persp(0.6, W / H, Math.max(0.5, this.dist - this.radius * 4), this.dist + this.radius * 6);
    const P = this.prog;
    gl.uniformMatrix4fv(gl.getUniformLocation(P, "uMvp"), false, mul(proj, view));
    // Licht von vorn oben links (Weltrichtung)
    const L = [-0.35, -0.45, 0.82], ln = Math.hypot(L[0], L[1], L[2]);
    gl.uniform3f(gl.getUniformLocation(P, "uLight"), L[0] / ln, L[1] / ln, L[2] / ln);
    const aPos = gl.getAttribLocation(P, "aPos"), aNrm = gl.getAttribLocation(P, "aNrm"), aUv = gl.getAttribLocation(P, "aUv");
    for (const m of this.meshes) {
      gl.bindBuffer(gl.ARRAY_BUFFER, m.buf);
      gl.enableVertexAttribArray(aPos); gl.vertexAttribPointer(aPos, 3, gl.FLOAT, false, 32, 0);
      if (aNrm >= 0) { gl.enableVertexAttribArray(aNrm); gl.vertexAttribPointer(aNrm, 3, gl.FLOAT, false, 32, 12); }
      if (aUv >= 0) { gl.enableVertexAttribArray(aUv); gl.vertexAttribPointer(aUv, 2, gl.FLOAT, false, 32, 24); }
      gl.uniform3f(gl.getUniformLocation(P, "uOff"), m.off[0], m.off[1], m.off[2]);
      if (!m.count) continue;
      gl.uniform2f(gl.getUniformLocation(P, "uRot"), Math.cos(m.rot), Math.sin(m.rot));
      gl.uniform1i(gl.getUniformLocation(P, "uFlat"), m.lines ? 1 : 0);
      gl.uniform1i(gl.getUniformLocation(P, "uUseTex"), m.tex ? 1 : 0);
      gl.uniform3f(gl.getUniformLocation(P, "uColor"), m.color[0], m.color[1], m.color[2]);
      if (m.tex) { gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, m.tex); gl.uniform1i(gl.getUniformLocation(P, "uTex"), 0); }
      if (m.ibuf) {
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, m.ibuf);
        gl.drawElements(m.lines ? gl.LINES : gl.TRIANGLES, m.count, gl.UNSIGNED_INT, 0);
      } else gl.drawArrays(m.lines ? gl.LINES : gl.TRIANGLES, 0, m.count);
    }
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
    if (this.r) {
      try { this.r.destroy(); this.r.free?.(); } catch { /* schon weg */ }
      this.r = null;
      // Grafik gleich freigeben (die Mac-App hält nur wenige Flächen mit Grafik)
      (this.canvas.getContext("webgl2") as WebGL2RenderingContext | null)?.getExtension("WEBGL_lose_context")?.loseContext();
      return;
    }
    if (!this.ok) return;
    for (const m of this.meshes) this.gl.deleteBuffer(m.buf);
    for (const t of new Set(this.meshes.map(m => m.tex))) if (t) this.gl.deleteTexture(t);
    this.meshes = [];
  }
}
