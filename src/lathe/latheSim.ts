/**
 * DREHEN SIMULIEREN – Bewegungen aus Programm oder Plan (gerechnet in Rust, lathesim.rs) und die 3D-Körper von Futter, Reitstock und Werkzeug. Das Material
 * und das Drehteil rechnet nur Rust (src-tauri/src/lathesim.rs, im Fenster als WebAssembly). Tests: tests/latheSim.test.ts.
 * Welt der 3D-Ansicht: x = Drehachse (rechts = Reitstock), −y = vorne beim Bediener, z = oben.
 */
import type { LathePlan, LatheTool } from "./turn.ts";
import { rustLathePart } from "../toolRust.ts";
import { rustNow, rustNowBin } from "../wasm/rustNow.ts";

export interface TurnMove { z0: number; r0: number; z1: number; r1: number; rapid: boolean; tool: LatheTool | null; line: number }
export interface TurnStock { R: number; front: number; stickOut: number }

export interface ProgLike { lines: string[]; n: number; x0: ArrayLike<number>; z0: ArrayLike<number>; x1: ArrayLike<number>; z1: ArrayLike<number>; type: ArrayLike<number>; line: ArrayLike<number> }
/** Auftrag für Rust: Länge des Kopfs, Kopf (JSON), dann die Rohdaten */
function withHead(head: object, ...parts: (Float64Array | Uint32Array | Uint8Array)[]): Uint8Array {
  const h = new TextEncoder().encode(JSON.stringify(head)), out = new Uint8Array(4 + h.length + parts.reduce((a, b) => a + b.byteLength, 0));
  new DataView(out.buffer).setUint32(0, h.length, true);
  out.set(h, 4);
  let at = 4 + h.length;
  for (const b of parts) { out.set(new Uint8Array(b.buffer, b.byteOffset, b.byteLength), at); at += b.byteLength; }
  return out;
}
/** Fahrten aus einem gelesenen Programm. k: X-Wert je mm Radius (z. B. −2 = Durchmesser, X+ zur Mitte). Werkzeug aus „T3“ in Kommentar oder Befehl */
export function movesFromProgram(p: ProgLike, k: number, tools: LatheTool[], rapidType: number): TurnMove[] {
  const n = p.n, x = new Float64Array(n * 4);
  [p.x0, p.z0, p.x1, p.z1].forEach((l, i) => { for (let m = 0; m < n; m++) x[i * n + m] = l[m]; });
  const line = new Uint32Array(n);
  for (let m = 0; m < n; m++) line[m] = p.line[m];
  const data = withHead({ n, k, tools: tools.map(t => [t.num, t.type === "turn"]) }, x, line, new TextEncoder().encode(p.lines.join("\n")));
  const r = rustNowBin("lathe_moves", data);
  if (r?.body.byteLength !== n * 36) { console.warn("lathe_moves: Rust gave no answer"); return []; }
  const v = new Float64Array(r.body, 0, n * 4), tool = new Int32Array(r.body, n * 32, n);
  const out: TurnMove[] = [];
  for (let i = 0; i < n; i++) out.push({ z0: v[i], r0: v[n + i], z1: v[2 * n + i], r1: v[3 * n + i], rapid: p.type[i] === rapidType, tool: tools[tool[i]] ?? null, line: p.line[i] });
  return out;
}

/** Fahrten direkt aus dem Plan (Dreh-Fenster); Anfang jeder Bearbeitung ist die sichere Stelle vor dem Teil */
export function planMoves(plan: LathePlan, s: { job: { stockD: number; safeX: number; faceAllow: number; safeZ: number } }): TurnMove[] {
  const runs = plan.runs.map(run => run.moves.map(m => [m.z, m.r, m.rapid]));
  const r = rustNow<(Omit<TurnMove, "tool"> & { tool: number })[]>("lathe_plan_moves", { runs, z: s.job.faceAllow + s.job.safeZ, r: s.job.stockD / 2 + s.job.safeX });
  if (!r) { console.warn("lathe_plan_moves: Rust gave no answer"); return []; }
  return r.map(m => ({ ...m, tool: plan.runs[m.tool].tool }));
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
export function pathLines(moves: TurnMove[], side: -1 | 1): { feed: Float32Array; rapid: Float32Array } {
  const n = moves.length, v = new Float64Array(n * 4), rapid = new Uint8Array(n);
  moves.forEach((m, i) => { v[i] = m.z0; v[n + i] = m.r0; v[2 * n + i] = m.z1; v[3 * n + i] = m.r1; rapid[i] = m.rapid ? 1 : 0; });
  const r = rustNowBin("lathe_lines", withHead({ n, side }, v, rapid));
  if (!r) { console.warn("lathe_lines: Rust gave no answer"); return { feed: new Float32Array(0), rapid: new Float32Array(0) }; }
  return { feed: new Float32Array(r.body, 0, r.head.feed), rapid: new Float32Array(r.body, r.head.feed * 4) };
}
