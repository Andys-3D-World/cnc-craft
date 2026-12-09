/**
 * WERKZEUG-BILDER AUS RUST (src-tauri/src/toolmesh.rs)
 *
 * Rust rechnet die Form der Fräser (Spannuten), die Teile der Drehbank (Futter, Reitstock, Werkzeug) und die Bilder für die Bibliothek –
 * sofort: aus der Rust-Oberfläche (rustUi.ts → setUiTools, src-ui/toolmeshw.rs), solange sie noch nicht geladen ist
 * (und in den Tests) aus dem Rechenkern (src-wasm: toolmesh_*, lathe_part). Eine eigene TypeScript-Rechnung gibt es nicht mehr.
 */
import type { ToolGeom } from "./toolGraphics";
import { rustNowBin } from "./wasm/rustNow.ts";

type Pt = [number, number];
/** Rust-Oberfläche (WebAssembly) mit tool_mill / tool_cutter / tool_picture */
let ui: any = null;
let uiFailed = false;
const enc = new TextEncoder();

/** von rustUi.ts gerufen, sobald die Rust-Oberfläche geladen ist (hier nicht importiert: sie zieht i18n mit) */
export function setUiTools(m: any) { ui = m && typeof m.tool_mill === "function" ? m : null; }
const uiNow = <T>(f: (m: any) => T): T | null => {
  if (!ui || uiFailed) return null;
  try { return f(ui); } catch (e) { uiFailed = true; console.warn("Rust tool mesh failed:", e); return null; }
};
/** Antwort als Bytes: Rust-Oberfläche, sonst der Rechenkern; null = keiner von beiden kann es */
function bytes(uiFn: string, cmd: string, key: string): Uint8Array | null {
  const now = uiNow(m => m[uiFn](key) as Uint8Array);
  if (now) return now;
  const r = rustNowBin(cmd, enc.encode(key));
  return r ? new Uint8Array(r.body) : null;
}

const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);
/** nur die Angaben, die das Bild braucht (keine Namen, Notizen …) */
export const toolJob = (tl: ToolGeom | null) => tl ? { type: tl.type, diameter: num(tl.diameter), flutes: num(tl.flutes), helix: tl.helix ?? null, coating: tl.coating ?? null } : null;

export interface HolderJob { R: number; shankR: number; fluteLen: number; stickout: number; holderR: number; holderH: number; spindleR: number; spindleH: number }
export interface MillMesh { solid: Float32Array; ghost: Float32Array }
const mills = new Map<string, MillMesh>();

/** Fräser + Schaft + Spannmutter + Spindelnase für die Simulation (null = Rust antwortet nicht) */
export function rustMillMesh(tl: ToolGeom | null, hd: HolderJob, outline: Pt[]): MillMesh | null {
  const job = { tool: toolJob(tl), holder: { r: hd.R, shankR: hd.shankR, fluteLen: hd.fluteLen, stickout: hd.stickout, holderR: hd.holderR, holderH: hd.holderH, spindleR: hd.spindleR, spindleH: hd.spindleH }, outline };
  const key = JSON.stringify(job), hit = mills.get(key);
  if (hit) return hit;
  const b = bytes("tool_mill", "toolmesh_mill", key);
  if (!b || b.byteLength < 4) return null;
  const n = new DataView(b.buffer, b.byteOffset).getUint32(0, true);
  const all = new Float32Array(b.buffer.slice(b.byteOffset + 4, b.byteOffset + b.byteLength));
  const m = { solid: all.slice(0, n), ghost: all.slice(n) };
  if (mills.size > 60) mills.clear();
  mills.set(key, m);
  return m;
}

export interface PictureJob { tool: ReturnType<typeof toolJob>; cut: Pt[]; rest: Pt[]; ring: [number, number, number] | null; view: "side" | "end"; frame: [number, number, number, number]; w: number; h: number }

/** Bild für die Bibliothek sofort: RGBA-Bytes, w × h (null = Rust antwortet nicht) */
export function rustPictureNow(job: PictureJob): Uint8ClampedArray | null {
  const b = bytes("tool_picture", "toolmesh_picture", JSON.stringify(job));
  if (!b || b.length !== job.w * job.h * 4) return null;
  return new Uint8ClampedArray(b.buffer, b.byteOffset, b.byteLength);
}

/** Netz der Drehbank (je Ecke 8 Zahlen, dazu Eckennummern) – wie Tri in lathe/latheSim.ts */
export interface LatheTri { data: Float32Array; index: Uint32Array }

/**
 * Futter, Reitstock und Werkzeug der Drehbank sofort aus Rust (src-ui/lathemesh.rs; Oberfläche, sonst der Rechenkern):
 * "chuck" { front, R } → Körper, Backen; "tail" { front, dia }; "tool" { tool, side } → Platte, Halter. null = Rust antwortet nicht
 */
export function rustLathePart(name: "chuck" | "tail" | "tool", spec: object): LatheTri[] | null {
  const key = JSON.stringify(spec);
  let b: Uint8Array | null = uiNow(m => typeof m.lathe_part === "function" ? m.lathe_part(name, key) as Uint8Array : null);
  if (!b) { const r = rustNowBin("lathe_part", enc.encode(JSON.stringify({ name, spec }))); b = r ? new Uint8Array(r.body) : null; }
  if (!b || b.byteLength < 4) return null;
  const buf = b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength), dv = new DataView(buf);
  const n = dv.getUint32(0, true), out: LatheTri[] = [];
  let at = 4 + n * 8;
  for (let i = 0; i < n; i++) {
    const nd = dv.getUint32(4 + i * 8, true), ni = dv.getUint32(8 + i * 8, true);
    out.push({ data: new Float32Array(buf, at, nd), index: new Uint32Array(buf, at + nd * 4, ni) });
    at += (nd + ni) * 4;
  }
  return at === buf.byteLength ? out : null;
}
