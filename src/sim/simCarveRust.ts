/**
 * MATERIALABTRAG LIVE IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (simcarve.rs)
 *
 * Rohdaten des gelesenen Programms (Kopf als JSON mit den Zeilen, dann die Bewegungen als f32) und eine Zusammenfassung
 * des Rasters (Maße, Prüfsumme über die Bits der Höhen, Warnungen, Halter). Verglichen wird nur, wenn LiveCarve von vorn
 * bis zum Ziel durchgerechnet hat (ein Sprung zurück nimmt einen gerundeten Zwischenstand). Nur Rechnen, läuft auch in Tests.
 */
import type { SimProgram } from "./gcodeParser.ts";
import { holderFor, type LiveCarve, type LiveCarveOptions } from "./simCarve.ts";

function hb(v: ArrayBufferView): number {
  const b = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  let h = 0x811c9dc5;
  for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i], 0x01000193) >>> 0;
  return h;
}

/**
 * Bis zu so vielen Bewegungen rechnet Rust den Materialabtrag (große Bild-Gravuren haben Millionen Zeilen). Darüber bleibt
 * das Material unberührt (die Konsole sagt es) – seit der Abtrag nur noch in Rust läuft, gibt es kein Rechnen im Fenster mehr.
 */
export const LIVE_CARVE_MAX_MOVES = 6_000_000;

/**
 * null = zu groß. linesAsText: die Zeilen als Text am Ende statt als JSON-Liste im Kopf (gleicher Inhalt; bei großen
 * Programmen spart das dem Fenster gut 0,05 s – die App nimmt diesen Weg, die festgehaltenen Testfälle den alten)
 */
export function liveCarveBody(p: SimProgram, o: LiveCarveOptions, target: [number, number], maxMoves = LIVE_CARVE_MAX_MOVES, linesAsText = false): Uint8Array | null {
  const n = p.n;
  if (n > maxMoves || p.lines.length > maxMoves + 100_000) return null;
  for (let i = 0; i < n; i++) if (p.line[i] >= 1 << 24) return null;
  const rot = p.rotary, raster = !!rot?.raster, face = !!rot?.raster?.face;
  const text = linesAsText && p.lines.length ? new TextEncoder().encode(p.lines.join("\n")) : null;
  const head = {
    o: { kind: o.kind, tools: o.tools, thickness: o.thickness, sMax: o.sMax, beam: o.beam, kerf: o.kerf, stock: o.stock ?? null },
    n, ...(text ? { linesBytes: text.length } : { lines: p.lines }), hasPlain: !!p.durPlain, target,
    ...(rot ? { rotary: { R: rot.R, along: rot.along, stock: rot.stock, raster, face } } : {})
  };
  const lists: ArrayLike<number>[] = [p.x0, p.y0, p.z0, p.x1, p.y1, p.z1, p.type, p.line, p.dur, ...(p.durPlain ? [p.durPlain] : []),
    ...(raster ? [rot!.raster!.x0, rot!.raster!.y0, rot!.raster!.z0, rot!.raster!.x1, rot!.raster!.y1, rot!.raster!.z1] : []), ...(face ? [rot!.raster!.face!] : [])];
  const h = new TextEncoder().encode(JSON.stringify(head));
  const out = new Uint8Array(4 + h.length + n * lists.length * 4 + (text ? text.length : 0));
  new DataView(out.buffer).setUint32(0, h.length, true);
  out.set(h, 4);
  let at = 4 + h.length;
  for (const l of lists) {
    // schon f32 (so liefert Rust das Programm): die Bytes direkt übernehmen, sonst Zahl für Zahl umwandeln
    if (l instanceof Float32Array && l.length >= n) out.set(new Uint8Array(l.buffer, l.byteOffset, n * 4), at);
    else { const f = new Float32Array(n); for (let i = 0; i < n; i++) f[i] = l[i]; out.set(new Uint8Array(f.buffer), at); }
    at += n * 4;
  }
  if (text) out.set(text, at);
  return out;
}

export function liveCarveSummary(c: LiveCarve, o: LiveCarveOptions) {
  const touched = (c as unknown as { touched: Int32Array | null }).touched;
  const tools = o.tools.length ? o.tools : [null];
  return {
    nx: c.nx, ny: c.ny, x0: c.x0, y0: c.y0, cell: c.cell, T: c.T, cutDose: c.cutDose,
    h: hb(Float32Array.from(c.h, v => v + 0)), touched: touched ? hb(touched) : null,
    warnings: c.warnings.map(w => ({ line: w.line, kind: w.kind })),
    holders: tools.map(t => { const h = holderFor(t); return { R: h.R, shankR: h.shankR, fluteLen: h.fluteLen, stickout: h.stickout, holderR: h.holderR }; })
  };
}
