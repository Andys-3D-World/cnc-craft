// How a polygon-clipping call goes to Rust (src-tauri/src/polyclip.rs, command "polyclip"): a JSON head (kind and number of points
// per ring), then all coordinates as f64 – so NaN, infinity and -0 arrive unchanged. Only tests/polyClipRust.test.ts uses it: the
// app itself calls polygon-clipping no more (9.12.2026, all areas are worked out inside Rust).
export type ClipOp = "union" | "intersection" | "xor" | "difference";
export interface ClipCall { op: ClipOp; geoms: unknown[] }
export type ClipResult = { ok: unknown } | { err: string };

/** How polygon-clipping reads an input: a single polygon becomes a list with one polygon.
 *  null = built so oddly (no list, a point without two numbers) that it is not compared */
function asMulti(g: unknown): unknown[][][] | null {
  if (!Array.isArray(g)) return null;
  let geom: any = g;
  try { if (typeof geom[0][0][0] === "number") geom = [geom]; } catch { /* empty or broken: leave it as polygon-clipping does */ }
  for (const poly of geom) {
    if (!Array.isArray(poly)) return null;
    for (const ring of poly) {
      if (!Array.isArray(ring)) return null;
      for (const p of ring) if (!Array.isArray(p) || typeof p[0] !== "number" || typeof p[1] !== "number") return null;
    }
  }
  return geom;
}

/** the raw data for Rust; null if an input cannot be compared */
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

/** the error text as Rust writes it: without the running number of the edge, access to null as "TypeError" */
export function clipError(e: unknown): string {
  if (e instanceof TypeError) return "TypeError";
  if (e instanceof RangeError) return "RangeError";
  return String(e instanceof Error ? e.message : e).replace(/#\d+/g, "#");
}

/** the result of a call as Rust returns it (NaN and infinity become null) */
export function clipResult(run: () => unknown): ClipResult {
  try { return { ok: JSON.parse(JSON.stringify(run())) }; } catch (e) { return { err: clipError(e) }; }
}
