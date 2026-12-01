/**
 * BILDGRAVUR IN RUST RECHNEN (src-tauri/src/imgraster.rs) – nur dort
 *
 * Hintergrund entfernen, umrechnen aufs Raster, verbessern, rastern. rasterNow: sofort als WebAssembly (für den G-Code
 * und die Vorschau im Browser); rasterInRust: in der App über die Brücke, auf allen Kernen (für die Anzeige, ohne das
 * Fenster aufzuhalten). Beides ist dieselbe Rechnung. Schlägt die Brücke fehl, rechnet für diese Sitzung die WebAssembly.
 * Geprüft mit tests/imgRasterRust.test.ts und den Tests in imgraster.rs.
 */
import type { Adjust, RasterSettings } from "./dither";
import { rustNowBin } from "../wasm/rustNow.ts";

const IN_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
let failed = false;

const num = (v: unknown) => typeof v === "number" && Number.isFinite(v);
const size = (v: unknown) => Number.isInteger(v) && (v as number) > 0;

/** Auftrag, wie imgraster.rs ihn erwartet. null = so nicht übertragbar (dann rechnet das TypeScript) */
export function rasterJob(sw: number, sh: number, gw: number, gh: number, a: Adjust, r: RasterSettings, bgTol: number | null = null): string | null {
  if (![sw, sh, gw, gh].every(size)) return null;
  if (![a.black, a.white, a.gamma, a.brightness, a.contrast, a.sharpen, a.denoise].every(num)) return null;
  if (a.local !== undefined && !num(a.local)) return null;
  if (a.curve !== undefined && !(Array.isArray(a.curve) && a.curve.every(p => Array.isArray(p) && p.length >= 2 && p.every(num)))) return null;
  if (!/^[a-z]+$/.test(String(r.method)) || ![r.threshold, r.cell, r.angle].every(num)) return null;
  const adjust = { black: a.black, white: a.white, gamma: a.gamma, brightness: a.brightness, contrast: a.contrast, sharpen: a.sharpen, denoise: a.denoise, invert: !!a.invert, local: a.local, curve: a.curve };
  if (bgTol !== null && !num(bgTol)) return null;
  return JSON.stringify({ sw, sh, gw, gh, adjust, raster: { method: r.method, threshold: r.threshold, cell: r.cell, angle: r.angle }, ...(bgTol !== null ? { bgTol } : {}) });
}

/** Sofort in Rust (WebAssembly): Graustufen des Quellbilds (sw × sh) → burn (gw × gh). Wirft, wenn es nicht geht */
export function rasterNow(base: Float32Array, sw: number, sh: number, gw: number, gh: number, a: Adjust, r: RasterSettings, bgTol: number | null = null): Float32Array {
  const job = rasterJob(sw, sh, gw, gh, a, r, bgTol);
  if (job === null) throw new Error("image engraving: the settings are not usable");
  const head = new TextEncoder().encode(JSON.stringify({ op: "run", job: JSON.parse(job) }));
  const data = new Uint8Array(4 + head.length + base.length * 4);
  new DataView(data.buffer).setUint32(0, head.length, true);
  data.set(head, 4);
  data.set(new Uint8Array(base.buffer, base.byteOffset, base.length * 4), 4 + head.length);
  const res = rustNowBin("imgraster_parts", data);
  if (!res) throw new Error("image engraving: no answer from Rust (WebAssembly)");
  return new Float32Array(res.body);
}

/** Rechnet Rust über die Brücke? (nur in der App und solange kein Aufruf fehlgeschlagen ist) */
export const rustRasterOn = () => IN_TAURI && !failed;

/** Bytes aus imgraster::encode zurück in „burn“ (Aufbau steht dort) */
export function decodeBurn(buf: ArrayBuffer, gw: number, gh: number): Float32Array {
  const head = new Uint32Array(buf, 0, 4), n = gw * gh, kind = head[2];
  if (head[0] !== gw || head[1] !== gh || buf.byteLength !== 16 + n * (kind ? 4 : 1)) throw new Error("imgraster: size");
  if (kind) return new Float32Array(buf.slice(16));
  return Float32Array.from(new Uint8Array(buf, 16, n));
}

/**
 * In der App über die Brücke rechnen: base = Graustufen des Quellbilds (sw × sh). Wirft bei einem Fehler – dann rechnet der Aufrufer sofort (rasterNow).
 */
export async function rasterInRust(base: Float32Array, sw: number, sh: number, gw: number, gh: number, a: Adjust, r: RasterSettings, bgTol: number | null = null): Promise<Float32Array> {
  const job = rasterJob(sw, sh, gw, gh, a, r, bgTol);
  if (job === null) throw new Error("imgraster: job");
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    const body = new Uint8Array(base.buffer, base.byteOffset, base.byteLength);
    const buf = await invoke<ArrayBuffer>("imgraster_run", body, { headers: { job } });
    return decodeBurn(buf, gw, gh);
  } catch (e) {
    failed = true;
    console.warn("imgraster: Rust did not answer over the bridge, calculating in the window (WebAssembly)", e);
    throw e;
  }
}
