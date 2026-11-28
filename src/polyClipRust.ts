/**
 * POLYGONE VERKNÜPFEN IN RUST – Aufruf für den Zwilling
 *
 * src-tauri/src/polyclip.rs rechnet polygon-clipping 0.15.7 Zeile für Zeile nach (union, intersection, xor,
 * difference). Hier wird ein Aufruf so verpackt, wie Rust ihn liest: Kopf als JSON (Art und Anzahl Punkte je Ring),
 * danach alle Koordinaten als f64 – so kommen auch NaN, ±Unendlich und −0 unverändert an.
 * Benutzt vom Test (tests/polyClipRust.test.ts) und von der Stichprobe in der App (polyClipCheck.ts).
 */
export type ClipOp = "union" | "intersection" | "xor" | "difference";
export interface ClipCall { op: ClipOp; geoms: unknown[] }
export type ClipResult = { ok: unknown } | { err: string };

/** Wie polygon-clipping eine Eingabe liest: ein einzelnes Polygon wird zu einer Liste mit einem Polygon.
 *  null = so seltsam aufgebaut (keine Liste, Punkt ohne zwei Zahlen), dass es nicht verglichen wird */
function asMulti(g: unknown): unknown[][][] | null {
  if (!Array.isArray(g)) return null;
  let geom: any = g;
  try { if (typeof geom[0][0][0] === "number") geom = [geom]; } catch { /* leer oder kaputt: wie in polygon-clipping so lassen */ }
  for (const poly of geom) {
    if (!Array.isArray(poly)) return null;
    for (const ring of poly) {
      if (!Array.isArray(ring)) return null;
      for (const p of ring) if (!Array.isArray(p) || typeof p[0] !== "number" || typeof p[1] !== "number") return null;
    }
  }
  return geom;
}

/** Punkte in allen Eingaben (für die Grenze der Stichprobe); -1 = nicht vergleichbar */
export function clipPoints(geoms: unknown[]): number {
  let n = 0;
  for (const g of geoms) {
    const m = asMulti(g);
    if (!m) return -1;
    for (const poly of m) for (const ring of poly) n += (ring as unknown[]).length;
  }
  return n;
}

/** Rohdaten für den Rust-Befehl polyclip_check; null, wenn eine Eingabe nicht vergleichbar ist */
export function polyClipBody(calls: ClipCall[]): Uint8Array | null {
  const head: { calls: { op: ClipOp; geoms: number[][][] }[] } = { calls: [] };
  const nums: number[] = [];
  for (const c of calls) {
    const geoms: number[][][] = [];
    for (const g of c.geoms) {
      const m = asMulti(g);
      if (!m) return null;
      geoms.push(m.map(poly => poly.map(ring => {
        for (const p of ring as number[][]) nums.push(p[0], p[1]);
        return (ring as unknown[]).length;
      })));
    }
    head.calls.push({ op: c.op, geoms });
  }
  const h = new TextEncoder().encode(JSON.stringify(head));
  const out = new Uint8Array(4 + h.length + nums.length * 8);
  const dv = new DataView(out.buffer);
  dv.setUint32(0, h.length, true);
  out.set(h, 4);
  for (let i = 0; i < nums.length; i++) dv.setFloat64(4 + h.length + i * 8, nums[i], true);
  return out;
}

/** Fehlermeldung wie Rust sie schreibt: ohne die laufende Nummer der Kante, Zugriffe auf null als "TypeError" */
export function clipError(e: unknown): string {
  if (e instanceof TypeError) return "TypeError";
  if (e instanceof RangeError) return "RangeError";
  return String(e instanceof Error ? e.message : e).replace(/#\d+/g, "#");
}

/** Ergebnis eines Aufrufs so, wie Rust es zurückgibt (NaN und Unendlich werden null) */
export function clipResult(run: () => unknown): ClipResult {
  try { return { ok: JSON.parse(JSON.stringify(run())) }; } catch (e) { return { err: clipError(e) }; }
}
