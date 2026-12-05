/**
 * DREHEN SIMULIEREN – Bewegungen aus Programm oder Plan und die 3D-Körper von Futter, Reitstock und Werkzeug. Das Material
 * und das Drehteil rechnet nur Rust (src-tauri/src/lathesim.rs, im Fenster als WebAssembly). Tests: tests/latheSim.test.ts.
 * Welt der 3D-Ansicht: x = Drehachse (rechts = Reitstock), −y = vorne beim Bediener, z = oben.
 */
import { cutterMesh } from "../sim/toolMesh.ts";
import { refDz, type LathePlan, type LatheTool } from "./turn.ts";
import { rustLathePart } from "../toolRust.ts";

export interface TurnMove { z0: number; r0: number; z1: number; r1: number; rapid: boolean; tool: LatheTool | null; line: number }
export interface TurnStock { R: number; front: number; stickOut: number }

export interface ProgLike { lines: string[]; n: number; x0: ArrayLike<number>; z0: ArrayLike<number>; x1: ArrayLike<number>; z1: ArrayLike<number>; type: ArrayLike<number>; line: ArrayLike<number> }
/** Fahrten aus einem gelesenen Programm. k: X-Wert je mm Radius (z. B. −2 = Durchmesser, X+ zur Mitte). Werkzeug aus „T3“ in Kommentar oder Befehl */
export function movesFromProgram(p: ProgLike, k: number, tools: LatheTool[], rapidType: number): TurnMove[] {
  const at: (LatheTool | null)[] = new Array(p.lines.length);
  let cur: LatheTool | null = tools.find(x => x.type === "turn") ?? tools[0] ?? null;
  for (let i = 0; i < p.lines.length; i++) {
    const m = /\bT(\d{1,4})\b/.exec(p.lines[i]);
    if (m) { const n = m[1].length > 2 ? parseInt(m[1].slice(0, 2)) : parseInt(m[1]); cur = tools.find(x => x.num === n) ?? cur; }
    at[i] = cur;
  }
  const out: TurnMove[] = [];
  for (let i = 0; i < p.n; i++) out.push({ z0: p.z0[i], r0: p.x0[i] / k, z1: p.z1[i], r1: p.x1[i] / k, rapid: p.type[i] === rapidType, tool: at[p.line[i]] ?? cur, line: p.line[i] });
  return out;
}

/** Fahrten direkt aus dem Plan (Dreh-Fenster); Anfang jeder Bearbeitung ist die sichere Stelle vor dem Teil */
export function planMoves(plan: LathePlan, s: { job: { stockD: number; safeX: number; faceAllow: number; safeZ: number } }): TurnMove[] {
  const out: TurnMove[] = [], z = s.job.faceAllow + s.job.safeZ, r = s.job.stockD / 2 + s.job.safeX;
  for (const run of plan.runs) {
    let a = { z, r };
    for (const m of run.moves) { out.push({ z0: a.z, r0: a.r, z1: m.z, r1: m.r, rapid: m.rapid, tool: run.tool, line: 0 }); a = { z: m.z, r: m.r }; }
  }
  return out;
}

// ---------------- 3D-Körper ----------------
export interface Tri { data: Float32Array; index: Uint32Array }
class Builder {
  private d: number[] = []; private ix: number[] = [];
  /** Vieleck (konvex) mit einer Normale */
  poly(pts: [number, number, number][], n: [number, number, number]) {
    const o = this.d.length / 8;
    for (const p of pts) this.d.push(p[0], p[1], p[2], n[0], n[1], n[2], 0, 0);
    for (let k = 2; k < pts.length; k++) this.ix.push(o, o + k - 1, o + k);
  }
  box(x0: number, x1: number, y0: number, y1: number, z0: number, z1: number) {
    const P = (x: number, y: number, z: number): [number, number, number] => [x, y, z];
    this.poly([P(x0, y0, z0), P(x1, y0, z0), P(x1, y0, z1), P(x0, y0, z1)], [0, -1, 0]); this.poly([P(x0, y1, z0), P(x1, y1, z0), P(x1, y1, z1), P(x0, y1, z1)], [0, 1, 0]);
    this.poly([P(x0, y0, z0), P(x0, y1, z0), P(x0, y1, z1), P(x0, y0, z1)], [-1, 0, 0]); this.poly([P(x1, y0, z0), P(x1, y1, z0), P(x1, y1, z1), P(x1, y0, z1)], [1, 0, 0]);
    this.poly([P(x0, y0, z0), P(x1, y0, z0), P(x1, y1, z0), P(x0, y1, z0)], [0, 0, -1]); this.poly([P(x0, y0, z1), P(x1, y0, z1), P(x1, y1, z1), P(x0, y1, z1)], [0, 0, 1]);
  }
  /** Strecke (x, r) um die x-Achse drehen, von a0 bis a1 */
  turn(xa: number, ra: number, xb: number, rb: number, seg: number, a0 = 0, a1 = 2 * Math.PI) {
    const l = Math.hypot(xb - xa, rb - ra);
    if (l < 1e-9 || (ra < 1e-9 && rb < 1e-9)) return;
    const nx = -(rb - ra) / l, nr = (xb - xa) / l, o = this.d.length / 8;
    for (let k = 0; k <= seg; k++) {
      const a = a0 + (a1 - a0) * k / seg, c = Math.cos(a), s = Math.sin(a);
      this.d.push(xa, ra * c, ra * s, nx, nr * c, nr * s, 0, 0, xb, rb * c, rb * s, nx, nr * c, nr * s, 0, 0);
      if (k) { const q = o + (k - 1) * 2; this.ix.push(q, q + 1, q + 2, q + 1, q + 3, q + 2); }
    }
  }
  /** Vieleck in der x/y-Ebene zwischen den Höhen z0 und z1 */
  prism(pts: [number, number][], z0: number, z1: number) {
    this.poly(pts.map(p => [p[0], p[1], z1] as [number, number, number]), [0, 0, 1]);
    this.poly(pts.map(p => [p[0], p[1], z0] as [number, number, number]), [0, 0, -1]);
    for (let k = 0; k < pts.length; k++) {
      const a = pts[k], b = pts[(k + 1) % pts.length], l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
      this.poly([[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]], [(b[1] - a[1]) / l, -(b[0] - a[0]) / l, 0]);
    }
  }
  /** Dreiecke aus sim/toolMesh.ts (je Ecke 10 Zahlen, Achse entlang z) übernehmen – hier liegt die Achse entlang x */
  swept(v: ArrayLike<number>) {
    const o = this.d.length / 8;
    for (let i = 0; i < v.length; i += 10) { this.d.push(v[i + 2], v[i], v[i + 1], v[i + 5], v[i + 3], v[i + 4], 0, 0); this.ix.push(o + i / 10); }
  }
  done(): Tri { return { data: new Float32Array(this.d), index: new Uint32Array(this.ix) }; }
}

/** Futter mit drei Backen; Vorderkante der Backen bei x = front */
export function chuckMeshes(front: number, R: number): { body: Tri; jaws: Tri } {
  // Rust-Oberfläche (src-ui/lathemesh.rs) rechnet dasselbe; sonst hier
  const rs = rustLathePart("chuck", { front, R });
  if (rs?.length === 2) return { body: rs[0], jaws: rs[1] };
  const body = new Builder(), jaws = new Builder(), Rc = Math.max(38, R * 1.7 + 12), jl = Math.max(10, Math.min(22, R * 0.6)), xb = front - jl, d = Math.max(22, Rc * 0.55);
  body.turn(xb - d, Rc, xb, Rc, 96); body.turn(xb, Rc, xb, R * 0.98, 96); body.turn(xb - d, 0, xb - d, Rc, 96);
  body.turn(xb - d - 26, Rc * 0.5, xb - d, Rc * 0.5, 64); body.turn(xb - d - 26, 0, xb - d - 26, Rc * 0.5, 64);
  for (let k = 0; k < 3; k++) {
    const a = k * 2 * Math.PI / 3 + Math.PI / 2, c = Math.cos(a), s = Math.sin(a), w = Math.max(5, Math.min(11, R * 0.45));
    // Backe als Kasten in eigener Lage, dann gedreht
    const b = new Builder();
    b.box(xb, front, R, Rc * 0.82, -w, w); b.box(xb - 0.5, xb + jl * 0.55, R, Rc * 0.97, -w, w);
    const t = b.done(), off = t.data.slice();
    for (let i = 0; i < off.length; i += 8) for (const o of [1, 4]) { const y = t.data[i + o], z = t.data[i + o + 1]; off[i + o] = y * c - z * s; off[i + o + 1] = y * s + z * c; }
    jaws.poly([], [0, 0, 0]);
    append(jaws, { data: off, index: t.index });
  }
  return { body: body.done(), jaws: jaws.done() };
}
function append(b: Builder, t: Tri) { const x = b as any, o = x.d.length / 8; for (const v of t.data) x.d.push(v); for (const v of t.index) x.ix.push(v + o); }
/** Körnerspitze (60°) mit Pinole ab x = front */
export function tailMesh(front: number, dia: number): Tri {
  const rs = rustLathePart("tail", { front, dia });
  if (rs?.length === 1) return rs[0];
  const b = new Builder(), R = Math.max(2, dia / 2), l = R / Math.tan(Math.PI / 6);
  b.turn(front - l * 0.35, 0, front + l * 0.65, R, 48); b.turn(front + l * 0.65, R, front + l * 0.65 + 18, R, 48); b.turn(front + l * 0.65 + 18, R, front + l * 0.65 + 18, R * 1.6, 48); b.turn(front + l * 0.65 + 18, R * 1.6, front + l * 0.65 + 60, R * 1.6, 48);
  return b.done();
}
/** Umriss der Schneide in der Ebene (z, r), Ursprung = programmierte Spitze */
export function insertOutline(t: LatheTool, size = 9): [number, number][] {
  const dz = refDz(t);
  if (t.type === "groove") return [[0, 0], [t.width, 0], [t.width, 22], [0, 22]];
  const eps = Math.max(10, t.eps), k = t.hand === "N" ? (180 - eps) / 2 : t.kappa, m = t.hand === "L" ? -1 : 1;
  const dir = (deg: number): [number, number] => { const a = deg * Math.PI / 180; return [-Math.cos(a) * m, Math.sin(a)]; };
  const a = dir(k), b = dir(k + eps), half = eps * Math.PI / 360, bl = Math.hypot(a[0] + b[0], a[1] + b[1]), bis = [(a[0] + b[0]) / bl, (a[1] + b[1]) / bl];
  // Mitte des Schneidenradius liegt um die Nase über dem tiefsten Punkt
  const c: [number, number] = [-dz, t.nose], apex: [number, number] = [c[0] - bis[0] * t.nose / Math.sin(half), c[1] - bis[1] * t.nose / Math.sin(half)], q = t.nose / Math.tan(half), L = Math.max(size, q * 2.5);
  const out: [number, number][] = [];
  const A: [number, number] = [apex[0] + a[0] * L, apex[1] + a[1] * L], B: [number, number] = [apex[0] + b[0] * L, apex[1] + b[1] * L];
  const ta: [number, number] = [apex[0] + a[0] * q, apex[1] + a[1] * q], tb: [number, number] = [apex[0] + b[0] * q, apex[1] + b[1] * q];
  out.push(A, ta);
  const w0 = Math.atan2(ta[1] - c[1], ta[0] - c[0]);
  let dw = Math.atan2(tb[1] - c[1], tb[0] - c[0]) - w0;
  while (dw > Math.PI) dw -= 2 * Math.PI;
  while (dw < -Math.PI) dw += 2 * Math.PI;
  for (let i = 1; i < 8 && t.nose > 0.01; i++) out.push([c[0] + t.nose * Math.cos(w0 + dw * i / 8), c[1] + t.nose * Math.sin(w0 + dw * i / 8)]);
  out.push(tb, B, [A[0] + b[0] * L, A[1] + b[1] * L]);
  return out;
}
/** Spiralbohrer: Umriss (Spitze 118°) und Nuten – für toolMeshes und für die Rechnung in Rust */
export function drillSpec(t: LatheTool): { outline: [number, number][]; look: { flutes: number; core: number; rate: number; split: number }; R: number; len: number } {
  const R = t.dia / 2, l = R / Math.tan(59 * Math.PI / 180), len = l + Math.max(30, t.dia * 5);
  return { outline: [[0, 0], [R, l], [R, len]], look: { flutes: 2, core: 0.34, rate: Math.tan(28 * Math.PI / 180) / Math.max(0.05, R), split: Infinity }, R, len };
}
/**
 * Werkzeug: Schneide und Halter, Ursprung = programmierte Spitze. side −1 = vorne, +1 = hinten.
 * Nur Bild: Wendeplatte mit erhöhter Mitte und Schraube, Bohrer als Spiralbohrer – die Schneidkante selbst ist insertOutline.
 */
export function toolMeshes(t: LatheTool, side: -1 | 1, drill?: ArrayLike<number>): { insert: Tri; holder: Tri } {
  // Rust-Oberfläche (src-ui/lathemesh.rs): Platte und Halter, beim Bohrer auch die Nuten
  const rs = rustLathePart("tool", { tool: { type: t.type, hand: t.hand, nose: t.nose, kappa: t.kappa, eps: t.eps, width: t.width, dia: t.dia }, side });
  if (rs?.length === 2) return { insert: rs[0], holder: rs[1] };
  const ins = new Builder(), hol = new Builder();
  if (t.type === "drill") {
    // drill = fertig gerechneter Bohrer (in der App aus Rust), sonst hier rechnen
    const d = drillSpec(t), v: number[] = [];
    if (!drill) cutterMesh(v, d.outline, d.look, [1, 1, 1], 1);
    ins.swept(drill ?? v);
    const x = d.len; hol.turn(x, 0, x, d.R + 8, 40); hol.turn(x, d.R + 8, x + 34, d.R + 8, 40);
    return { insert: ins.done(), holder: hol.done() };
  }
  const o = insertOutline(t), P = o.map(p => [p[0], side * p[1]] as [number, number]);
  ins.prism(P, -3, 0);
  const z0 = Math.min(...o.map(p => p[0])), z1 = Math.max(...o.map(p => p[0])), r1 = Math.max(...o.map(p => p[1])), r0 = t.type === "groove" ? 16 : Math.max(t.nose + 2, r1 * 0.45);
  if (t.type === "turn") {
    // Mitte der Platte (zwischen den beiden äußeren Ecken): erhöhte Fläche hinter der Spanleitstufe, darin die Schraube
    const A = P[0], B = P[P.length - 2], c: [number, number] = [(A[0] + B[0]) / 2, (A[1] + B[1]) / 2];
    ins.prism(P.map(q => [c[0] + (q[0] - c[0]) * 0.7, c[1] + (q[1] - c[1]) * 0.7] as [number, number]), 0, 0.3);
    const rs = Math.max(0.8, Math.min(2.2, Math.hypot(A[0] - B[0], A[1] - B[1]) * 0.16)), ring: [number, number][] = [];
    for (let k = 0; k < 18; k++) ring.push([c[0] + rs * Math.cos(k * Math.PI / 9), c[1] + rs * Math.sin(k * Math.PI / 9)]);
    hol.prism(ring, 0.3, 0.75);
  }
  const w = Math.max(t.type === "groove" ? t.width + 6 : 11, z1 - z0), x0 = t.type === "groove" ? z0 - 1 : t.hand === "L" ? z1 - w : t.hand === "N" ? (z0 + z1) / 2 - w / 2 : z0, yA = side * r0, yB = side * (r1 + 38);
  hol.box(x0 + 0.4, x0 + w, Math.min(yA, yB), Math.max(yA, yB), -14, -3);
  hol.box(x0 + 0.4, x0 + w, Math.min(side * (r1 + 2), yB), Math.max(side * (r1 + 2), yB), -3, 1.5);
  return { insert: ins.done(), holder: hol.done() };
}
/** Bahnen als Linien (Eilgang und Vorschub getrennt) in der Ebene der Schneide */
export function pathLines(moves: TurnMove[], side: -1 | 1): { feed: number[]; rapid: number[] } {
  const feed: number[] = [], rapid: number[] = [];
  moves.forEach((m, i) => { if (i < 2) return; (m.rapid ? rapid : feed).push(m.z0, side * m.r0, 0.05, m.z1, side * m.r1, 0.05); });
  return { feed, rapid };
}
