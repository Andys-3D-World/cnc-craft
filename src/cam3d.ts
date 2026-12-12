/**
 * 3D-FRÄSEN (Relief, Schale, Freiform aus einem STL-Modell) – Teil im Frontend
 *
 * Gerechnet wird im App-Kern (src-tauri/src/cam3d.rs): Drop-Cutter, Schrupp-Schichten, Schlicht-Zeilen.
 * Hier: Modell als Binär-STL hinüberschicken, Bahnen abholen und daraus G-Code machen – genau wie cam.ts:
 * G21/G90, sichere Höhe, je Werkzeug Drehzahl und Vorschub, zwischen Schruppen und Schlichten Werkzeugwechsel (M0).
 * Z 0 = Material-Oberkante = Oberkante des Modells.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ascii, tMm } from "./i18n/i18n";
import { millSpindle, withOwnLines } from "./gcodeRust";
import { spindleCode } from "./spindleDir";
import { DEFAULT_PLUNGE, MillingTool, toolNumber, cutDiameter } from "./toolLibrary";
import { toolChangeGcode } from "./toolChange";
import { postCtx } from "./post/postContext";
import { rustNowBin } from "./wasm/rustNow.ts";

/**
 * Bahn im Vorschub: kind 0 = Schruppen, 1 = Schlichten; top = höchstens bis hier steht noch Material;
 * a = Drehachse von mehreren Seiten: vorher A auf diesen Winkel (Grad) drehen
 */
export interface Path3D { kind: number; layer: number; top: number; pts: Float32Array; a?: number }

export interface Op3D {
  tool: MillingTool;
  stepDown: number;
  stepOver: number;
  allowance: number;
  dir: "x" | "y" | "xy" | "angle" | "z" | "spiral" | "radial" | "scallop" | "pencil";
  tolerance: number;
  /** weitere Angaben für den Rechenkern (cam3d.rs → ToolOp), z. B. Winkel der Zeilen – kommen fertig aus Rust */
  more?: object;
}

export interface Job3D {
  /** linke untere Ecke auf dem Bett, Größe und Modellhöhe in mm */
  place: { x0: number; y0: number; sizeX: number; sizeY: number; height: number };
  margin: boolean;
  rough: Op3D | null;
  finish: Op3D | null;
  /** Gravieren auf der Modellfläche: Werkzeug für den G-Code, allowance = Tiefe (die Linien gehen über more an Rust) */
  engrave?: Op3D | null;
  name: string;
  /** Drehachse (rotary3d.ts): Rohteil höher als das Modell, tiefste Höhe, Fräsbereich */
  stockTop?: number;
  floor?: number;
  bounds?: [number, number, number, number];
  /** weitere Angaben für den Rechenkern (cam3d.rs → Job), z. B. gewählte Flächen – kommen fertig aus Rust */
  more?: object;
}

/** G-Code-Varianten für die Drehachse: rundum (keine Rampe, am Ende nur X parken) / mehrere Seiten (A zurück auf 0) */
export interface Gcode3dOpts { rotary?: "wrap" | "index" }

/** Dreiecke (9 Werte je Dreieck) als Binär-STL */
export function meshToStl(pos: Float32Array): Uint8Array {
  const n = Math.floor(pos.length / 9);
  const buf = new ArrayBuffer(84 + n * 50);
  const dv = new DataView(buf);
  dv.setUint32(80, n, true);
  for (let i = 0; i < n; i++) {
    const o = 84 + i * 50 + 12; // Normale bleibt 0 – wird drüben neu berechnet
    for (let k = 0; k < 9; k++) dv.setFloat32(o + k * 4, pos[i * 9 + k], true);
  }
  return new Uint8Array(buf);
}

/** Modell an den App-Kern geben; Antwort: Anzahl Dreiecke */
export async function loadModel3d(pos: Float32Array): Promise<number> {
  return invoke<number>("cam3d_load", meshToStl(pos));
}

/** Form des Fräsers für den Rechenkern: Kugel, konisch (Kugelspitze + Kegel) oder wie ein Schaftfräser */
export function cutterShape(tool: MillingTool): CutterShape {
  const taper = tool.type === "taper" && tool.angle > 0;
  return { ball: tool.type === "ball", diameter: cutDiameter(tool), taperAngle: taper ? tool.angle : 0, tipDia: taper ? tool.tipDia : 0 };
}
export interface CutterShape { ball: boolean; diameter: number; taperAngle: number; tipDia: number }

/** Bahnen rechnen. onProgress(0…1, "rough" | "finish") */
export async function computePaths3d(job: Job3D, onProgress: (f: number, stage: string) => void): Promise<Path3D[]> {
  const op = (o: Op3D | null) => o && {
    ...cutterShape(o.tool), stepDown: o.stepDown, stepOver: o.stepOver,
    allowance: o.allowance, dir: o.dir, tolerance: o.tolerance, ...o.more
  };
  const un = await listen<{ p: number; stage: string }>("cam3d-progress", e => onProgress(e.payload.p, e.payload.stage));
  try {
    const buf = await invoke<ArrayBuffer>("cam3d_compute", {
      job: { place: job.place, margin: job.margin, rough: op(job.rough), finish: op(job.finish), stockTop: job.stockTop ?? 0, floor: job.floor ?? null, bounds: job.bounds ?? null, ...job.more }
    });
    return decodePaths3d(buf);
  } finally { un(); }
}

/** Drehachse rundum: Höhenfeld aus dem App-Kern (cam3d.rs → rotary_field), Modell vorher mit loadModel3d laden */
export async function computeRotaryField(job: CutterShape & { allowance: number; x0: number; dx: number; nx: number; nt: number; core: number },
  onProgress: (f: number) => void): Promise<Float32Array> {
  const un = await listen<{ p: number; stage: string }>("cam3d-progress", e => onProgress(e.payload.p));
  try {
    const buf = await invoke<ArrayBuffer>("cam3d_rotary", { job });
    return new Float32Array(buf.slice(0));
  } finally { un(); }
}

export function cancelPaths3d() { invoke("cam3d_cancel").catch(() => { /* egal */ }); }

/** Aufbau siehe cam3d.rs → encode: u32 Anzahl, je Bahn u32 kind, u32 layer, f32 top, u32 n, n × xyz (f32) */
export function decodePaths3d(buf: ArrayBuffer): Path3D[] {
  const dv = new DataView(buf);
  const out: Path3D[] = [];
  let o = 4;
  const count = dv.getUint32(0, true);
  for (let i = 0; i < count; i++) {
    const kind = dv.getUint32(o, true), layer = dv.getUint32(o + 4, true), top = dv.getFloat32(o + 8, true), n = dv.getUint32(o + 12, true);
    o += 16;
    const pts = new Float32Array(n * 3);
    for (let k = 0; k < n * 3; k++) pts[k] = dv.getFloat32(o + k * 4, true);
    o += n * 12;
    out.push({ kind, layer, top, pts });
  }
  return out;
}

/** Texte im G-Code (übersetzt, ASCII) – Rust setzt die Platzhalter selbst ein */
const GC3D_TEXTS = ["c3d.gcHead", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.toolList", "gc.toolListItem", "gc.spindleOff", "gc.toolLoad",
  "gc.toolChange", "gc.tool", "gc.spindleOn", "gc.spinUp", "gc.feed", "c3d.gcRough", "c3d.gcFinish", "c3d.gcEngrave", "c3d.gcLayer", "r3d.gcSide", "gc.park", "gc.end"];

/** Auftrag für Rust (src-wasm/gcode3d.rs, Befehl cam3d_gcode); null = Werte, die JSON nicht tragen kann → Fenster rechnet selbst */
export function packGcode3d(paths: Path3D[], job: Job3D, opts: Gcode3dOpts, stats: boolean): Uint8Array | null {
  const fin = (v: unknown) => typeof v === "number" && Number.isFinite(v);
  const opt = (v: unknown) => v === undefined || v === null || fin(v);
  const op = (o: Op3D | null) => {
    if (!o) return null;
    const t = o.tool;
    if (!fin(t.diameter) || !fin(o.allowance) || !fin(o.stepDown) || ![t.feedrate, t.plungeFeed, t.rpm, t.rampAngle].every(opt)) return undefined;
    return {
      tool: { name: ascii(String(t.name)), diameter: t.diameter, feedrate: t.feedrate, plungeFeed: t.plungeFeed, rpm: t.rpm, rampAngle: t.rampAngle,
        change: toolChangeGcode(toolNumber(t), "") },
      allowance: o.allowance, stepDown: o.stepDown,
    };
  };
  const rough = op(job.rough), finish = op(job.finish), engrave = op(job.engrave ?? null);
  if (rough === undefined || finish === undefined || engrave === undefined) return null;
  let size = 0;
  for (const p of paths) {
    if (p.pts.length % 3 || !fin(p.top) || !(p.a === undefined || fin(p.a))) return null;
    size += 28 + p.pts.length * 4;
  }
  const head = new TextEncoder().encode(JSON.stringify({
    name: ascii(String(job.name)), rough, finish, engrave, spindle: spindleCode("M3"), toolTable: !!postCtx.toolTable, defaultPlunge: DEFAULT_PLUNGE,
    rotary: opts.rotary ?? "", stats, texts: stats ? {} : Object.fromEntries(GC3D_TEXTS.map(k => [k, ascii(tMm(k))])),
  }));
  const buf = new Uint8Array(4 + head.length + size), dv = new DataView(buf.buffer);
  dv.setUint32(0, head.length, true);
  buf.set(head, 4);
  let o = 4 + head.length;
  for (const p of paths) {
    dv.setUint32(o, p.kind, true); dv.setUint32(o + 4, p.layer, true);
    dv.setFloat64(o + 8, p.top, true); dv.setFloat64(o + 16, p.a ?? NaN, true); dv.setUint32(o + 24, p.pts.length, true);
    o += 28;
    buf.set(new Uint8Array(p.pts.buffer, p.pts.byteOffset, p.pts.length * 4), o);
    o += p.pts.length * 4;
  }
  return buf;
}

/** Länge (m) je Art und grobe Laufzeit (min) – aus Rust (src-wasm/gcode3d.rs); ohne Antwort alles 0 */
export function stats3d(paths: Path3D[], job: Job3D): { rough: number; finish: number; minutes: number } {
  const buf = packGcode3d(paths, job, {}, true);
  const r = buf && rustNowBin("cam3d_gcode", buf);
  const h = r?.head;
  if (h && typeof h.rough === "number" && typeof h.finish === "number" && typeof h.minutes === "number") return { rough: h.rough, finish: h.finish, minutes: h.minutes };
  return { rough: 0, finish: 0, minutes: 0 };
}

/** G-Code für Schruppen + Schlichten – nur aus Rust (src-wasm/gcode3d.rs); wirft, wenn Rust nicht antwortet */
export function gcode3d(paths: Path3D[], job: Job3D, opts: Gcode3dOpts = {}): string {
  const buf = packGcode3d(paths, job, opts, false);
  const r = buf && rustNowBin("cam3d_gcode", buf);
  if (r && typeof r.head?.n === "number" && r.body.byteLength === r.head.n) return withOwnLines(new TextDecoder().decode(r.body), "mill", [`(${ascii(tMm("gc.own"))})`, `(${ascii(tMm("gc.ownEnd"))})`], millSpindle(k => tMm(k))).gcode;
  throw new Error("cam3d_gcode: no answer from Rust (WebAssembly)");
}

