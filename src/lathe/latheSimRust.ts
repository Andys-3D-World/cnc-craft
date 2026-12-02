/**
 * AUFTRAG FÜR DIE DREHBANK-SIMULATION IN RUST (lathesim.rs, im Fenster als WebAssembly: latheView.ts)
 *
 * Die Bewegungen mit der Nummer ihres Werkzeugs, die Werkzeuge im Format von latheRust.ts (Winkel der Schneide fertig
 * gerechnet), das Rohteil. Nur Daten umstellen, läuft auch in den Tests.
 */
import type { TurnMove, TurnStock } from "./latheSim.ts";
import type { LatheTool } from "./turn.ts";
import { latheToolForRust } from "./latheRust.ts";

export function latheSimJob(moves: TurnMove[], stock: TurnStock, side: number, targets: [number, number][] = []) {
  const tools: LatheTool[] = [];
  const idx = (t: LatheTool | null) => { if (!t) return -1; let i = tools.indexOf(t); if (i < 0) { tools.push(t); i = tools.length - 1; } return i; };
  const mv = moves.map(m => ({ z0: m.z0, r0: m.r0, z1: m.z1, r1: m.r1, rapid: m.rapid, tool: idx(m.tool), line: m.line }));
  return {
    moves: mv, stock: { R: stock.R, front: stock.front, stickOut: stock.stickOut }, targets, side,
    tools: tools.map(t => latheToolForRust(t))
  };
}
