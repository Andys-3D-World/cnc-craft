/**
 * DREHEN SIMULIEREN – Bewegungen aus Programm oder Plan und die 3D-Körper von Futter, Reitstock und Werkzeug. Das Material
 * und das Drehteil rechnet nur Rust (src-tauri/src/lathesim.rs, im Fenster als WebAssembly). Tests: tests/latheSim.test.ts.
 * Welt der 3D-Ansicht: x = Drehachse (rechts = Reitstock), −y = vorne beim Bediener, z = oben.
 */
import type { LathePlan, LatheTool } from "./turn.ts";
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
const none = (): Tri => ({ data: new Float32Array(0), index: new Uint32Array(0) });

/** Futter mit drei Backen; Vorderkante der Backen bei x = front (Rust: src-ui/lathemesh.rs) */
export function chuckMeshes(front: number, R: number): { body: Tri; jaws: Tri } {
  const rs = rustLathePart("chuck", { front, R });
  return rs?.length === 2 ? { body: rs[0], jaws: rs[1] } : { body: none(), jaws: none() };
}
/** Körnerspitze (60°) mit Pinole ab x = front */
export function tailMesh(front: number, dia: number): Tri {
  const rs = rustLathePart("tail", { front, dia });
  return rs?.length === 1 ? rs[0] : none();
}
/**
 * Werkzeug: Schneide und Halter, Ursprung = programmierte Spitze. side −1 = vorne, +1 = hinten.
 * Nur Bild: Wendeplatte mit erhöhter Mitte und Schraube, Bohrer als Spiralbohrer mit Nuten (Rust: src-ui/lathemesh.rs).
 */
export function toolMeshes(t: LatheTool, side: -1 | 1): { insert: Tri; holder: Tri } {
  const rs = rustLathePart("tool", { tool: { type: t.type, hand: t.hand, nose: t.nose, kappa: t.kappa, eps: t.eps, width: t.width, dia: t.dia }, side });
  return rs?.length === 2 ? { insert: rs[0], holder: rs[1] } : { insert: none(), holder: none() };
}
/** Bahnen als Linien (Eilgang und Vorschub getrennt) in der Ebene der Schneide */
export function pathLines(moves: TurnMove[], side: -1 | 1): { feed: number[]; rapid: number[] } {
  const feed: number[] = [], rapid: number[] = [];
  moves.forEach((m, i) => { if (i < 2) return; (m.rapid ? rapid : feed).push(m.z0, side * m.r0, 0.05, m.z1, side * m.r1, 0.05); });
  return { feed, rapid };
}
