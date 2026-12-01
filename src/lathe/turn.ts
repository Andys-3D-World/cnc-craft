/**
 * DREHEN – reine Rechnung (Tests: tests/lathe.test.ts)
 *
 * Koordinaten: z entlang der Drehachse (0 = Planfläche des fertigen Teils, negativ = zum Futter), r = Radius.
 * Die Kontur ist eine Höhenlinie p[i] über z. Jedes Werkzeug hat eine Form t(dz): so weit liegt seine Unterkante an der Stelle
 * dz über dem tiefsten Punkt der Schneide (Schneidenradius, dann die zwei Schneidkanten als Geraden).
 *   dilate(p, t): wie tief darf das Werkzeug an jeder Stelle, ohne die Kontur zu verletzen (damit ist der Schneidenradius
 *                 genau eingerechnet, und wo der Stahl nicht hinkommt, bleibt von selbst Material stehen)
 *   sweep(S, …):  was nach einer Fahrt vom Material übrig ist
 * Alle Bahnen entstehen so, und jede fertige Bahn wird noch einmal gegen das Restmaterial gefahren (check()).
 */
export interface LatheTool {
  id: string; num: number; name: string;
  type: "turn" | "groove" | "drill";
  hand: "R" | "L" | "N";   // R: schneidet zum Futter hin, L: vom Futter weg, N: neutral
  nose: number;            // Schneidenradius (mm)
  kappa: number;           // Einstellwinkel der Hauptschneide (Grad)
  eps: number;             // Spitzenwinkel der Platte (Grad)
  width: number;           // Stechbreite (mm)
  dia: number;             // Bohrer-Ø
  ap: number;              // Zustellung je Seite (mm); Stechen/Bohren: Spanbruch-Schritt
  feed: number;            // mm je Umdrehung
  vcPct: number;           // Schnittgeschwindigkeit in % der Werkstoff-Vorgabe
}
export type OpKind = "face" | "rough" | "finish" | "drill" | "groove" | "part";
export interface LatheOp { kind: OpKind; on: boolean; tool: string; z?: number; width?: number; d?: number; depth?: number }
export interface LatheJob {
  stockD: number;     // Rohteil-Ø
  faceAllow: number;  // Rohteil steht so weit vor der Planfläche
  stickOut: number;   // Länge von der Planfläche des fertigen Teils bis zum Futter
  margin: number;     // Abstand zum Futter, den keine Schneide unterschreitet
  allowX: number; allowZ: number; // Schlichtaufmaß (X je Seite)
  vc: number;         // Schnittgeschwindigkeit des Werkstoffs (m/min)
  maxRpm: number;
  safeX: number; safeZ: number;   // Freifahren: über dem Rohteil / vor der Planfläche
  clear: number;      // kleiner Sicherheitsabstand
  tailOn: boolean; tailD: number; tailZ: number; // Reitstock/Spitze: Ø und vorderste Stelle
  ops: LatheOp[];
}
export interface Pt { z: number; r: number }
export interface Move { rapid: boolean; z: number; r: number; feed: number; op: number } // programmierte Punkte
export interface OpRun { op: LatheOp; tool: LatheTool; rpm: number; moves: Move[]; passes: number; rpms: number[] }
export interface LatheIssue { code: string; op: number; v?: number; hard: boolean }

const HUGE = 1e9, EPS = 1e-6;
const rad = (d: number) => d * Math.PI / 180;

// ---------------- Raster ----------------
export interface Grid { z0: number; h: number; n: number }
export const makeGrid = (zMin: number, zMax: number, h: number): Grid => ({ z0: Math.floor(zMin / h) * h, h, n: Math.ceil((zMax - Math.floor(zMin / h) * h) / h) + 1 });
const zOf = (g: Grid, i: number) => g.z0 + i * g.h;
const iOf = (g: Grid, z: number) => Math.max(0, Math.min(g.n - 1, Math.round((z - g.z0) / g.h)));

// ---------------- Werkzeugform ----------------
export interface Shape { flat: number; nose: number; aL: number; aR: number } // aL/aR: Kantenwinkel links/rechts (Grad, 90 = senkrecht)
export function shapeOf(t: LatheTool): Shape {
  if (t.type === "groove") return { flat: t.width / 2, nose: 0, aL: 90, aR: 90 };
  if (t.type === "drill") return { flat: t.dia / 2, nose: 0, aL: 90, aR: 90 };
  const main = Math.min(90, t.kappa), back = Math.max(1, Math.min(90, 180 - t.kappa - t.eps));
  if (t.hand === "N") { const a = Math.min(90, (180 - t.eps) / 2); return { flat: 0, nose: t.nose, aL: a, aR: a }; }
  return t.hand === "R" ? { flat: 0, nose: t.nose, aL: main, aR: back } : { flat: 0, nose: t.nose, aL: back, aR: main };
}
const mirror = (s: Shape): Shape => ({ ...s, aL: s.aR, aR: s.aL });
/** Abstand der programmierten Spitze von der Mitte des Schneidenradius */
export function refDz(t: LatheTool): number {
  if (t.type === "groove") return -t.width / 2;
  if (t.type === "drill") return 0;
  return t.hand === "R" ? -t.nose : t.hand === "L" ? t.nose : 0;
}

/** Werkzeug-Unterkante über dem tiefsten Punkt an der Stelle dz (für Tests und Zeichnung) */
export function toolEdge(s: Shape, dz: number): number {
  if (s.flat) return Math.abs(dz) <= s.flat + EPS ? 0 : HUGE;
  const a = rad(dz < 0 ? s.aL : s.aR), d = Math.abs(dz), d0 = s.nose * Math.sin(a);
  if (d <= d0 + EPS) return s.nose - Math.sqrt(Math.max(0, s.nose * s.nose - d * d));
  return (dz < 0 ? s.aL : s.aR) >= 90 - EPS ? HUGE : s.nose * (1 - Math.cos(a)) + (d - d0) * Math.tan(a);
}

/** F[c] = max über i von p[i] − t(z_i − z_c): so tief darf der tiefste Punkt der Schneide an der Stelle c */
export function dilate(p: Float64Array, g: Grid, s: Shape): Float64Array {
  const n = g.n, h = g.h, F = new Float64Array(n).fill(-HUGE);
  const kL = Math.floor((s.flat || s.nose * Math.sin(rad(s.aL))) / h + 1e-6), kR = Math.floor((s.flat || s.nose * Math.sin(rad(s.aR))) / h + 1e-6);
  const off = new Float64Array(kL + kR + 1);
  for (let k = -kL; k <= kR; k++) off[k + kL] = toolEdge(s, k * h);
  for (let c = 0; c < n; c++) {
    let best = -HUGE;
    for (let k = Math.max(-kL, -c), e = Math.min(kR, n - 1 - c); k <= e; k++) { const v = p[c + k] - off[k + kL]; if (v > best) best = v; }
    F[c] = best;
  }
  if (!s.flat) {
    const side = (a: number, k0: number, dir: 1 | -1) => {
      if (a >= 90 - EPS) return;
      const tan = Math.tan(rad(a)), c0 = s.nose * (1 - Math.cos(rad(a))) - s.nose * Math.sin(rad(a)) * tan;
      let run = -HUGE;
      for (let q = 0; q < n; q++) {
        const c = dir < 0 ? q : n - 1 - q, i = c + dir * (k0 + 1); // dir −1: Material links vom Werkzeug
        run -= tan * h;
        if (i >= 0 && i < n && p[i] - tan * (k0 + 1) * h > run) run = p[i] - tan * (k0 + 1) * h;
        if (run - c0 > F[c]) F[c] = run - c0;
      }
    };
    side(s.aL, kL, -1);
    side(s.aR, kR, 1);
  }
  return F;
}

/** Restmaterial nach einer geraden Fahrt des tiefsten Punkts von (c1, r1) nach (c2, r2) */
export function sweep(S: Float64Array, g: Grid, s: Shape, z1: number, r1: number, z2: number, r2: number) {
  const A = new Float64Array(g.n).fill(-HUGE), a = Math.min(z1, z2), b = Math.max(z1, z2);
  const i0 = Math.max(0, Math.ceil((a - g.z0) / g.h - 1e-6)), i1 = Math.min(g.n - 1, Math.floor((b - g.z0) / g.h + 1e-6));
  const put = (i: number, r: number) => { if (-r > A[i]) A[i] = -r; };
  if (b - a < EPS) put(iOf(g, a), Math.min(r1, r2));
  else for (let i = i0; i <= i1; i++) put(i, r1 + (r2 - r1) * (zOf(g, i) - z1) / (z2 - z1));
  const E = dilate(A, g, mirror(s));
  for (let i = 0; i < g.n; i++) if (-E[i] < S[i]) S[i] = -E[i] > 1e-6 ? -E[i] : -HUGE; // bis zur Mitte: dort ist kein Material mehr
}

/** Bahn vereinfachen (Douglas-Peucker) */
export function simplify(pts: Pt[], tol: number): Pt[] {
  if (pts.length < 3) return pts.slice();
  const keep = new Uint8Array(pts.length); keep[0] = keep[pts.length - 1] = 1;
  const st: [number, number][] = [[0, pts.length - 1]];
  while (st.length) {
    const [a, b] = st.pop()!, A = pts[a], B = pts[b], dz = B.z - A.z, dr = B.r - A.r, l = Math.hypot(dz, dr);
    let bi = -1, bd = tol;
    for (let i = a + 1; i < b; i++) {
      const d = l < 1e-9 ? Math.hypot(pts[i].z - A.z, pts[i].r - A.r) : Math.abs((pts[i].z - A.z) * dr - (pts[i].r - A.r) * dz) / l;
      if (d > bd) { bd = d; bi = i; }
    }
    if (bi >= 0) { keep[bi] = 1; st.push([a, bi], [bi, b]); }
  }
  return pts.filter((_, i) => keep[i]);
}

/** Drehzahl aus Schnittgeschwindigkeit, begrenzt */
export const rpmFor = (vc: number, d: number, max: number) => Math.max(1, Math.round(Math.min(max, vc * 1000 / (Math.PI * Math.max(0.5, d)))));

export interface LathePlan { runs: OpRun[]; issues: LatheIssue[]; grid: Grid; profile: Float64Array; stock: Float64Array; left: Float64Array; seconds: number; partLen: number }

export interface PlanInput { job: LatheJob; tools: LatheTool[]; profile: Pt[][] } // Kontur: rechtes Ende bei z = 0

// ---------------- G-Code ----------------
export interface LatheOut { xMode: "radius" | "dia" | "g8" | "g7"; xSign: 1 | -1; spindle: "auto" | "m8" | "hand"; dir: "M3" | "M4" }
export interface LatheText { (key: string, v?: Record<string, string | number>): string } // fertiger Kommentar ohne Klammern
// ---------------- Vorgaben ----------------
export const DEFAULT_LATHE_TOOLS: LatheTool[] = [
  { id: "l1", num: 1, name: "CCMT 80 R0.4", type: "turn", hand: "R", nose: 0.4, kappa: 95, eps: 80, width: 0, dia: 0, ap: 0.5, feed: 0.1, vcPct: 100 },
  { id: "l2", num: 2, name: "VCMT 35 R0.2", type: "turn", hand: "R", nose: 0.2, kappa: 93, eps: 35, width: 0, dia: 0, ap: 0.2, feed: 0.05, vcPct: 120 },
  { id: "l3", num: 3, name: "MGMN 2 mm", type: "groove", hand: "N", nose: 0, kappa: 90, eps: 0, width: 2, dia: 0, ap: 0.8, feed: 0.03, vcPct: 40 },
  { id: "l4", num: 4, name: "HSS 5 mm", type: "drill", hand: "N", nose: 0, kappa: 90, eps: 0, width: 0, dia: 5, ap: 2, feed: 0.05, vcPct: 25 },
];
/** vorsichtige Schnittgeschwindigkeiten (m/min) für Wendeplatten auf kleinen Drehbänken */
export const LATHE_MATERIALS: { id: string; vc: number; kc: number }[] = [
  { id: "alu", vc: 150, kc: 800 }, { id: "brass", vc: 120, kc: 900 }, { id: "steel", vc: 90, kc: 2000 }, { id: "stainless", vc: 60, kc: 2400 }, { id: "plastic", vc: 150, kc: 300 },
];
/** benötigte Leistung in W (Schruppen) */
export const powerW = (vc: number, ap: number, f: number, kc: number) => vc * ap * f * kc / 60;
