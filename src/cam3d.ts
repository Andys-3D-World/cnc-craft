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
import { spindleCode } from "./spindleDir";
import { DEFAULT_PLUNGE, MillingTool, toolNumber, cutDiameter } from "./toolLibrary";
import { toolChangeGcode } from "./toolChange";
import { postCtx } from "./post/postContext";
import { rustNowBin } from "./wasm/rustNow.ts";

const SAFE_Z = 5.0;     // wie cam.ts
const CLEAR = 1.0;      // so weit über dem Material im Eilgang anfahren, dann eintauchen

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
  dir: "x" | "y" | "xy";
  tolerance: number;
}

export interface Job3D {
  /** linke untere Ecke auf dem Bett, Größe und Modellhöhe in mm */
  place: { x0: number; y0: number; sizeX: number; sizeY: number; height: number };
  margin: boolean;
  rough: Op3D | null;
  finish: Op3D | null;
  name: string;
  /** Drehachse (rotary3d.ts): Rohteil höher als das Modell, tiefste Höhe, Fräsbereich */
  stockTop?: number;
  floor?: number;
  bounds?: [number, number, number, number];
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
    allowance: o.allowance, dir: o.dir, tolerance: o.tolerance
  };
  const un = await listen<{ p: number; stage: string }>("cam3d-progress", e => onProgress(e.payload.p, e.payload.stage));
  try {
    const buf = await invoke<ArrayBuffer>("cam3d_compute", {
      job: { place: job.place, margin: job.margin, rough: op(job.rough), finish: op(job.finish), stockTop: job.stockTop ?? 0, floor: job.floor ?? null, bounds: job.bounds ?? null }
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

const pathLen = (p: Path3D) => {
  let L = 0;
  for (let i = 3; i < p.pts.length; i += 3) L += Math.hypot(p.pts[i] - p.pts[i - 3], p.pts[i + 1] - p.pts[i - 2], p.pts[i + 2] - p.pts[i - 1]);
  return L;
};

/** Texte im G-Code (übersetzt, ASCII) – Rust setzt die Platzhalter selbst ein */
const GC3D_TEXTS = ["c3d.gcHead", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.toolList", "gc.toolListItem", "gc.spindleOff", "gc.toolLoad",
  "gc.toolChange", "gc.tool", "gc.spindleOn", "gc.spinUp", "gc.feed", "c3d.gcRough", "c3d.gcFinish", "c3d.gcLayer", "r3d.gcSide", "gc.park", "gc.end"];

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
  const rough = op(job.rough), finish = op(job.finish);
  if (rough === undefined || finish === undefined) return null;
  let size = 0;
  for (const p of paths) {
    if (p.pts.length % 3 || !fin(p.top) || !(p.a === undefined || fin(p.a))) return null;
    size += 28 + p.pts.length * 4;
  }
  const head = new TextEncoder().encode(JSON.stringify({
    name: ascii(String(job.name)), rough, finish, spindle: spindleCode("M3"), toolTable: !!postCtx.toolTable, defaultPlunge: DEFAULT_PLUNGE,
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

/** Länge (m) je Art und grobe Laufzeit (min) – aus Rust, sonst hier gerechnet */
export function stats3d(paths: Path3D[], job: Job3D): { rough: number; finish: number; minutes: number } {
  const buf = packGcode3d(paths, job, {}, true);
  const r = buf && rustNowBin("cam3d_gcode", buf);
  const h = r?.head;
  if (h && typeof h.rough === "number" && typeof h.finish === "number" && typeof h.minutes === "number") return { rough: h.rough, finish: h.finish, minutes: h.minutes };
  return stats3dTs(paths, job);
}

/** dieselbe Rechnung in TypeScript (Ersatz ohne WebAssembly, Vergleich in tests/gcode3dRust.test.ts) */
export function stats3dTs(paths: Path3D[], job: Job3D): { rough: number; finish: number; minutes: number } {
  let r = 0, f = 0;
  for (const p of paths) { if (p.kind === 0) r += pathLen(p); else f += pathLen(p); }
  const feed = (o: Op3D | null) => Math.max(10, o?.tool.feedrate || 600);
  // + etwa 3 s je Bahn für Hochfahren, Anfahren, Eintauchen
  const minutes = r / feed(job.rough) + f / feed(job.finish) + paths.length * 0.05;
  return { rough: r / 1000, finish: f / 1000, minutes };
}

/** G-Code für Schruppen + Schlichten – aus Rust (src-wasm/gcode3d.rs), sonst hier gerechnet */
export function gcode3d(paths: Path3D[], job: Job3D, opts: Gcode3dOpts = {}): string {
  const buf = packGcode3d(paths, job, opts, false);
  const r = buf && rustNowBin("cam3d_gcode", buf);
  if (r && typeof r.head?.n === "number" && r.body.byteLength === r.head.n) return new TextDecoder().decode(r.body);
  return gcode3dTs(paths, job, opts);
}

/** dieselbe Rechnung in TypeScript (Ersatz ohne WebAssembly, Vergleich in tests/gcode3dRust.test.ts) */
export function gcode3dTs(paths: Path3D[], job: Job3D, opts: Gcode3dOpts = {}): string {
  const c = (key: string, p?: Record<string, string | number>) => `(${ascii(tMm(key, p))})`;
  const f3 = (v: number) => v.toFixed(3);
  const ops = ([[job.rough, 0], [job.finish, 1]] as [Op3D | null, number][])
    .filter(([o, k]) => o && paths.some(p => p.kind === k)) as [Op3D, number][];
  let g = `${c("c3d.gcHead", { name: job.name })}\n`;
  g += `G21 ${c("gc.unitMm")}\n`;
  g += `G90 ${c("gc.absolute")}\n`;
  g += `G0 Z${SAFE_Z.toFixed(2)} ${c("gc.safeZ")}\n`;
  if (ops.length > 1) {
    g += `${c("gc.toolList", { n: ops.length })}\n`;
    ops.forEach(([o], i) => { g += `${c("gc.toolListItem", { i: i + 1, name: o.tool.name, d: o.tool.diameter.toFixed(1) })}\n`; });
  }
  // nur geänderte Achsen schreiben (kürzerer G-Code)
  let lx = NaN, ly = NaN, lz = NaN, la = 0;
  const move = (cmd: "G0" | "G1", x: number | null, y: number | null, z: number | null, extra = "") => {
    let s = cmd;
    if (x !== null && f3(x) !== f3(lx)) { s += ` X${f3(x)}`; lx = x; }
    if (y !== null && f3(y) !== f3(ly)) { s += ` Y${f3(y)}`; ly = y; }
    if (z !== null && f3(z) !== f3(lz)) { s += ` Z${f3(z)}`; lz = z; }
    if (s !== cmd || extra) g += s + extra + "\n";
  };
  ops.forEach(([o, kind], gi) => {
    const tl = o.tool;
    const feed = Math.max(10, Math.round(tl.feedrate || 600));
    const plunge = Math.max(10, Math.round(tl.plungeFeed || DEFAULT_PLUNGE));
    const rpm = Math.round(tl.rpm || 10000);
    if (gi > 0) {
      g += `\nG0 Z${SAFE_Z.toFixed(2)}\n`; lz = SAFE_Z;
      g += `M5 ${c("gc.spindleOff")}\n`;
      g += `${toolChangeGcode(toolNumber(tl), c(postCtx.toolTable ? "gc.toolLoad" : "gc.toolChange", { i: gi + 1, name: tl.name, d: tl.diameter.toFixed(1) }))}\n`;
    } else if (postCtx.toolTable) {
      // Datei für eine Steuerung mit Werkzeugtabelle (post/postContext.ts): auch das erste Werkzeug mit Nummer
      g += `${toolChangeGcode(toolNumber(tl), c("gc.toolLoad", { i: gi + 1, name: tl.name, d: tl.diameter.toFixed(1) }))}\n`;
    }
    g += `\n${c("gc.tool", { name: tl.name, d: tl.diameter.toFixed(1) })}\n`;
    g += `${spindleCode("M3")} S${rpm} ${c("gc.spindleOn", { rpm })}\n`;
    if (gi > 0) g += `G4 P2 ${c("gc.spinUp")}\n`;
    g += `F${feed} ${c("gc.feed", { f: feed })}\n`;
    g += kind === 0 ? `${c("c3d.gcRough", { a: o.allowance, z: o.stepDown })}\n` : `${c("c3d.gcFinish")}\n`;
    lz = SAFE_Z;
    let layer = -1;
    for (const p of paths) {
      if (p.kind !== kind || p.pts.length < 3) continue;
      const P = p.pts, n = P.length / 3;
      if (kind === 0 && p.layer !== layer) { layer = p.layer; g += `${c("c3d.gcLayer", { z: P[2].toFixed(2) })}\n`; }
      // hoch, hinfahren, bis knapp über das Material, eintauchen
      move("G0", null, null, SAFE_Z);
      // mehrere Seiten: oben die Drehachse auf die nächste Seite drehen
      if (p.a !== undefined && Math.abs(p.a - la) > 1e-6) { la = p.a; g += `G0 A${+p.a.toFixed(4)} ${c("r3d.gcSide", { a: +p.a.toFixed(1) })}\n`; }
      move("G0", P[0], P[1], null);
      const approach = Math.min(SAFE_Z, p.top + CLEAR);
      if (approach < SAFE_Z - 1e-6) move("G0", null, null, approach);
      // rundum: Bahnen folgen der Oberfläche – die Rampe (gerade schräg nach unten) könnte ins Modell fahren
      const ramp = kind === 0 && !opts.rotary && (tl.rampAngle ?? 0) > 0 && approach - P[2] > 0.2;
      if (ramp) rampIn(P, approach, Math.min(45, tl.rampAngle!), Math.max(1, tl.diameter), plunge, move);
      else move("G1", null, null, P[2], ` F${plunge}`);
      let first = true;
      for (let i = 1; i < n; i++) {
        move("G1", P[i * 3], P[i * 3 + 1], P[i * 3 + 2], first ? ` F${feed}` : "");
        first = false;
      }
    }
    move("G0", null, null, SAFE_Z);
  });
  // rundum: A nicht zurückdrehen (stünde nach vielen Umdrehungen sonst lange); mehrere Seiten: A wieder auf 0
  const park = opts.rotary === "wrap" ? "G0 X0" : opts.rotary === "index" ? "G0 X0 Y0 A0" : "G0 X0 Y0";
  g += `\nG0 Z${SAFE_Z.toFixed(2)}\nM5 ${c("gc.spindleOff")}\n${park} ${c("gc.park")}\nM30 ${c("gc.end")}\n`;
  return g;
}

/**
 * Rampe: auf dem ersten Stück der Bahn (bis 3 × Ø) hin und her, dabei schräg nach unten – endet genau am Startpunkt
 * auf Tiefe. Das Stück liegt in der Fläche, die in dieser Schicht ohnehin ausgeräumt wird.
 */
function rampIn(P: Float32Array, zTop: number, angle: number, dia: number, plunge: number,
  move: (cmd: "G0" | "G1", x: number | null, y: number | null, z: number | null, extra?: string) => void) {
  const z0 = P[2], n = P.length / 3;
  const stretch: [number, number][] = [[P[0], P[1]]];
  let L = 0;
  for (let i = 1; i < n && L < 3 * dia; i++) {
    const d = Math.hypot(P[i * 3] - stretch[stretch.length - 1][0], P[i * 3 + 1] - stretch[stretch.length - 1][1]);
    if (d < 1e-6) continue;
    L += d; stretch.push([P[i * 3], P[i * 3 + 1]]);
  }
  if (L < 0.5) { move("G1", null, null, z0, ` F${plunge}`); return; }
  const drop = zTop - z0;
  const trips = Math.max(1, Math.ceil(drop / Math.tan(angle * Math.PI / 180) / (2 * L)));
  const slope = drop / (2 * L * trips);
  let travelled = 0, first = true;
  const back = [...stretch].reverse();
  for (let k = 0; k < trips; k++) for (const seq of [stretch, back]) for (let i = 1; i < seq.length; i++) {
    travelled += Math.hypot(seq[i][0] - seq[i - 1][0], seq[i][1] - seq[i - 1][1]);
    move("G1", seq[i][0], seq[i][1], Math.max(z0, zTop - slope * travelled), first ? ` F${plunge}` : "");
    first = false;
  }
  move("G1", null, null, z0);
}
