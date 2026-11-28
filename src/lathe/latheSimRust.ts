/**
 * DREHEN SIMULIEREN IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (lathesim.rs)
 *
 * Auftrag: die Bewegungen mit der Nummer ihres Werkzeugs, die Werkzeuge im Format von latheRust.ts (Winkel der Schneide
 * fertig gerechnet), das Rohteil. Zusammenfassung: Raster, Warnungen, Prüfsummen über die Bits von Außenform, Bohrung,
 * Netzen und Bahnen. Angezeigt wird weiter die Simulation des Fensters. Nur Rechnen, läuft auch in den Tests.
 */
import { partMeshes, pathLines, type LatheReplay, type Tri, type TurnMove, type TurnStock } from "./latheSim.ts";
import { shapeOf, type LatheTool } from "./turn.ts";

const trig = (deg: number) => { const a = deg * Math.PI / 180; return [Math.sin(a), Math.cos(a), Math.tan(a)]; };
function hb(v: ArrayBufferView): number {
  const b = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  let h = 0x811c9dc5;
  for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i], 0x01000193) >>> 0;
  return h;
}
/** −0 als 0 (JSON überträgt −0 nicht: eine −0 in den Bewegungen kommt in Rust als 0 an) */
const f64 = (v: ArrayLike<number>) => hb(Float64Array.from(v, x => x + 0));
const f32 = (v: Float32Array) => hb(Float32Array.from(v, x => x + 0));
const tri = (t: Tri) => ({ n: t.data.length, data: f32(t.data), index: hb(t.index) });

export function latheSimJob(moves: TurnMove[], stock: TurnStock, side: number, targets: [number, number][] = []) {
  const tools: LatheTool[] = [];
  const idx = (t: LatheTool | null) => { if (!t) return -1; let i = tools.indexOf(t); if (i < 0) { tools.push(t); i = tools.length - 1; } return i; };
  const mv = moves.map(m => ({ z0: m.z0, r0: m.r0, z1: m.z1, r1: m.r1, rapid: m.rapid, tool: idx(m.tool), line: m.line }));
  return {
    moves: mv, stock: { R: stock.R, front: stock.front, stickOut: stock.stickOut }, targets, side,
    tools: tools.map(t => { const s = shapeOf(t); return { id: t.id, num: t.num, name: t.name, type: t.type, hand: t.hand, nose: t.nose, width: t.width, dia: t.dia, ap: t.ap, feed: t.feed, vcPct: t.vcPct, aL: s.aL, aR: s.aR, trigL: trig(s.aL), trigR: trig(s.aR) }; })
  };
}

/** Zusammenfassung des Stands gleich nach `new LatheReplay` – targets ändern den Stand der Simulation (nur in Tests) */
export function latheSimSummary(r: LatheReplay, moves: TurnMove[], stock: TurnStock, side: -1 | 1, targets: [number, number][] = []) {
  const state = (mesh: boolean) => ({
    S: f64(r.S), bore: f64(r.bore),
    ...(mesh ? { mesh: [false, true].flatMap(cut => { const m = partMeshes(r, stock.R, cut); return [tri(m.raw), tri(m.done), tri(m.face)]; }) } : {})
  });
  const end = state(true);
  const at = targets.map(([i, f]) => { r.setTarget(i, f); return state(false); });
  const p = pathLines(moves, side);
  return { grid: { z0: r.g.z0, h: r.g.h, n: r.g.n }, warnings: [...r.warnings], end, at, feed: f64(p.feed), rapid: f64(p.rapid), lines: [p.feed.length, p.rapid.length] };
}
