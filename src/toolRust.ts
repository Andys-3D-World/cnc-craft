/**
 * WERKZEUG-BILDER AUS RUST (src-tauri/src/toolmesh.rs)
 *
 * Rust rechnet die Form der Fräser (Spannuten) und die Bilder für die Bibliothek. Ist die Rust-Oberfläche geladen
 * (rustUi.ts → setUiTools, src-ui/toolmeshw.rs), kommt die Antwort sofort – in der App und im Browser. Sonst in der
 * App über einen Tauri-Befehl einen Augenblick später: bis dahin heißt das Ergebnis "wait", danach wird `ready`
 * gerufen und neu gezeichnet. Ohne beides (Tests) kommt null und es rechnet dieselbe Rechnung in TypeScript
 * (sim/toolMesh.ts, toolRender.ts). Schlägt ein Aufruf fehl, bleibt es für diese Sitzung beim nächsten Weg.
 */
import type { ToolGeom } from "./toolGraphics";

type Pt = [number, number];
export type Wait = "wait";
const IN_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
let failed = false;
/** Rust-Oberfläche (WebAssembly) mit tool_mill / tool_cutter / tool_picture – rechnet sofort */
let ui: any = null;
let uiFailed = false;

/** von rustUi.ts gerufen, sobald die Rust-Oberfläche geladen ist (hier nicht importiert: sie zieht i18n mit) */
export function setUiTools(m: any) { ui = m && typeof m.tool_mill === "function" ? m : null; }
const uiNow = <T>(f: (m: any) => T): T | null => {
  if (!ui || uiFailed) return null;
  try { return f(ui); } catch (e) { uiFailed = true; console.warn("Rust tool mesh failed:", e); return null; }
};

/** Rechnet Rust? (nur in der App, und nur solange kein Aufruf fehlgeschlagen ist) */
export const rustOn = () => IN_TAURI && !failed;
export const rustFailed = () => { failed = true; };

async function call(cmd: string, job: unknown): Promise<ArrayBuffer> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<ArrayBuffer>(cmd, { job });
}
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);
/** nur die Angaben, die das Bild braucht (keine Namen, Notizen …) */
export const toolJob = (tl: ToolGeom | null) => tl ? { type: tl.type, diameter: num(tl.diameter), flutes: num(tl.flutes), helix: tl.helix ?? null, coating: tl.coating ?? null } : null;

export interface HolderJob { R: number; shankR: number; fluteLen: number; stickout: number; holderR: number; holderH: number; spindleR: number; spindleH: number }
export interface MillMesh { solid: Float32Array; ghost: Float32Array }
const mills = new Map<string, MillMesh | Wait>();

/** Fräser + Schaft + Spannmutter + Spindelnase für die Simulation */
export function rustMillMesh(tl: ToolGeom | null, hd: HolderJob, outline: Pt[], ready: () => void): MillMesh | Wait | null {
  if (!rustOn() && !ui) return null;
  const job = { tool: toolJob(tl), holder: { r: hd.R, shankR: hd.shankR, fluteLen: hd.fluteLen, stickout: hd.stickout, holderR: hd.holderR, holderH: hd.holderH, spindleR: hd.spindleR, spindleH: hd.spindleH }, outline };
  const key = JSON.stringify(job), hit = mills.get(key);
  if (hit) return hit;
  const now = uiNow(m => {
    const b: Uint8Array = m.tool_mill(key), n = new DataView(b.buffer, b.byteOffset).getUint32(0, true);
    const all = new Float32Array(b.buffer.slice(b.byteOffset + 4, b.byteOffset + b.byteLength));
    return { solid: all.slice(0, n), ghost: all.slice(n) };
  });
  if (now) { if (mills.size > 60) mills.clear(); mills.set(key, now); return now; }
  if (!rustOn()) return null;
  if (mills.size > 60) mills.clear();
  mills.set(key, "wait");
  call("toolmesh_mill", job).then(buf => {
    const n = new Uint32Array(buf, 0, 1)[0], all = new Float32Array(buf, 4);
    mills.set(key, { solid: all.slice(0, n), ghost: all.slice(n) });
  }).catch(() => { failed = true; mills.delete(key); }).then(ready);
  return "wait";
}

export interface LookJob { flutes: number; core: number; rate: number; split: number }
const cutters = new Map<string, Float32Array | Wait>();

/** Nur der Schneidenteil (Bohrer an der Drehbank), Farbe weiß – je Ecke 10 Zahlen wie cutterMesh */
export function rustCutter(outline: Pt[], look: LookJob, ready: () => void): Float32Array | Wait | null {
  if (!rustOn() && !ui) return null;
  const job = { outline, look: { flutes: look.flutes, core: look.core, rate: look.rate, split: Number.isFinite(look.split) ? look.split : null } };
  const key = JSON.stringify(job), hit = cutters.get(key);
  if (hit) return hit;
  const now = uiNow(m => { const b: Uint8Array = m.tool_cutter(key); return new Float32Array(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength)); });
  if (now) { if (cutters.size > 60) cutters.clear(); cutters.set(key, now); return now; }
  if (!rustOn()) return null;
  if (cutters.size > 60) cutters.clear();
  cutters.set(key, "wait");
  call("toolmesh_cutter", job).then(buf => { cutters.set(key, new Float32Array(buf)); })
    .catch(() => { failed = true; cutters.delete(key); }).then(ready);
  return "wait";
}

export interface PictureJob { tool: ReturnType<typeof toolJob>; cut: Pt[]; rest: Pt[]; ring: [number, number, number] | null; view: "side" | "end"; frame: [number, number, number, number]; w: number; h: number }

/** Bild für die Bibliothek sofort aus der Rust-Oberfläche (null = nicht geladen oder gescheitert) */
export function rustPictureNow(job: PictureJob): Uint8ClampedArray | null {
  return uiNow(m => {
    const b: Uint8Array = m.tool_picture(JSON.stringify(job));
    if (b.length !== job.w * job.h * 4) throw new Error("picture size");
    return new Uint8ClampedArray(b.buffer, b.byteOffset, b.byteLength);
  });
}

/** Bild für die Bibliothek: RGBA-Bytes, w × h */
export async function rustPicture(job: PictureJob): Promise<Uint8ClampedArray> {
  const px = new Uint8ClampedArray(await call("toolmesh_picture", job));
  if (px.length !== job.w * job.h * 4) throw new Error("picture size");
  return px;
}

/** Netz der Drehbank (je Ecke 8 Zahlen, dazu Eckennummern) – wie Tri in lathe/latheSim.ts */
export interface LatheTri { data: Float32Array; index: Uint32Array }

/**
 * Futter, Reitstock und Werkzeug der Drehbank sofort aus der Rust-Oberfläche (src-ui/lathemesh.rs):
 * "chuck" { front, R } → Körper, Backen; "tail" { front, dia }; "tool" { tool, side } → Platte, Halter. null = nicht geladen
 */
export function rustLathePart(name: "chuck" | "tail" | "tool", spec: object): LatheTri[] | null {
  return uiNow(m => {
    if (typeof m.lathe_part !== "function") return null;
    const b: Uint8Array = m.lathe_part(name, JSON.stringify(spec));
    const buf = b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength), dv = new DataView(buf);
    const n = dv.getUint32(0, true), out: LatheTri[] = [];
    let at = 4 + n * 8;
    for (let i = 0; i < n; i++) {
      const nd = dv.getUint32(4 + i * 8, true), ni = dv.getUint32(8 + i * 8, true);
      out.push({ data: new Float32Array(buf, at, nd), index: new Uint32Array(buf, at + nd * 4, ni) });
      at += (nd + ni) * 4;
    }
    if (at !== buf.byteLength) throw new Error("lathe_part: size");
    return out;
  });
}
