/**
 * DREHEN: der Auftrag für Rust (src-tauri/src/lathe.rs) – dort entstehen Plan (Bahnen, Kontur, Rohteil, Laufzeit) und
 * G-Code; planFromRust macht aus Rusts Plan den LathePlan, den das Drehbank-Fenster zeichnet.
 * Was hier mit Winkelfunktionen gerechnet wird (Sinus, Kosinus, Tangens der beiden Schneidkanten je Werkzeug), geht
 * fertig mit – die letzte Stelle kann zwischen dem Fenster und Rust abweichen. Texte und Werkzeugnamen gehen schon ohne
 * Umlaute und Klammern mit (asc = ascii aus i18n.ts, in den Tests eine einfache Fassung).
 */
import { shapeOf, type LatheJob, type LathePlan, type LatheOut, type LatheTool, type Pt } from "./turn.ts";

/** gleiche Zahl wie JOB_VERSION in lathe.rs */
export const LATHE_JOB_VERSION = 1;

export const LATHE_TEXT_KEYS = ["title", "mm", "abs", "feedMin", "g7", "g8", "off", "on", "spinUp", "tool", "hand", "handOff", "end",
  "op.face", "op.rough", "op.finish", "op.drill", "op.groove", "op.part"];

const trig = (deg: number) => { const a = deg * Math.PI / 180; return [Math.sin(a), Math.cos(a), Math.tan(a)]; };

/** Ein Werkzeug so, wie Rust es liest (Winkel der Schneide und ihre Winkelfunktionen fertig gerechnet) */
export function latheToolForRust(t: LatheTool, asc: (s: string) => string = s => s) {
  const s = shapeOf(t);
  return { id: t.id, num: t.num, name: asc(t.name), type: t.type, hand: t.hand, nose: t.nose, width: t.width, dia: t.dia, ap: t.ap, feed: t.feed, vcPct: t.vcPct,
    aL: s.aL, aR: s.aR, trigL: trig(s.aL), trigR: trig(s.aR) };
}

/** text(key) = Vorlage des Kommentars lathe.gc.<key> mit Platzhaltern, asc = Text ohne Umlaute und Klammern */
export function latheRustJob(job: LatheJob, tools: LatheTool[], profile: Pt[][], out: LatheOut, text: (key: string) => string, asc: (s: string) => string) {
  return {
    version: LATHE_JOB_VERSION, job, profile, out,
    tools: tools.map(t => latheToolForRust(t, asc)),
    texts: Object.fromEntries(LATHE_TEXT_KEYS.map(k => [k, asc(text(k))])),
  };
}

/** Rusts Plan (lathe_plan): Bearbeitung und Werkzeug als Nummer, Zahlenreihen als Listen (null = keine Zahl) */
export interface RustLathePlan {
  runs: { op: number; tool: number; rpm: number; moves: { rapid: boolean; z: number; r: number; feed: number }[]; passes: number; rpms: number[] }[];
  issues: { code: string; op: number; v?: number | null; hard: boolean }[];
  grid: { z0: number; h: number; n: number };
  profile: (number | null)[]; stock: (number | null)[]; left: (number | null)[];
  seconds: number; partLen: number;
}
const f64 = (a: (number | null)[]) => Float64Array.from(a, v => (v === null ? NaN : v));
/** Rusts Plan als LathePlan (Bearbeitung und Werkzeug wieder als Objekt aus job.ops / tools) */
export function planFromRust(r: RustLathePlan, job: LatheJob, tools: LatheTool[]): LathePlan {
  return {
    runs: r.runs.map(x => ({ op: job.ops[x.op], tool: tools[x.tool], rpm: x.rpm, passes: x.passes, rpms: x.rpms, moves: x.moves.map(m => ({ ...m, op: x.op })) })),
    issues: r.issues.map(i => ({ code: i.code, op: i.op, hard: i.hard, ...(i.v === undefined || i.v === null ? {} : { v: i.v }) })),
    grid: r.grid, profile: f64(r.profile), stock: f64(r.stock), left: f64(r.left), seconds: r.seconds, partLen: r.partLen,
  };
}
