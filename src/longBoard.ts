/**
 * LANGE PLATTE WEITERSCHIEBEN – reine Rechnung (Tests: tests/longBoard.test.ts)
 *
 * Ein Teil, das länger als die Maschine ist, wird in Abschnitten gefräst: Nach jedem Abschnitt schiebt man die Platte um ein
 * festes Maß S zurück. Zwei Passstifte in der Opferplatte und passende Löcher in der Platte sorgen dafür, dass es genau stimmt:
 * Abschnitt k bohrt Löcher im Abstand S hinter den Stiften; nach dem Schieben liegen sie genau auf den Stiften.
 *
 * Geteilt wird das fertige Programm (nicht die Zeichnung): So stimmen Fräserversatz, Taschen, Stege und Werkzeuge von selbst.
 * Abschnitt k bekommt alle Schnitte seines Fensters, um k·S verschoben. Die Fenster überlappen etwas. An der Grenze fährt
 * der Fräser hoch und taucht im Nachbar-Abschnitt an derselben Stelle wieder ein – senkrecht, im Eintauch-Vorschub.
 */
import { rustNow } from "./wasm/rustNow.ts";
/** Rechnung nur in Rust (longboard.rs, sofort als WebAssembly) */
function lbNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("long_board_parts", args);
  if (r === null) throw new Error(`long_board_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}

export type Axis = "x" | "y";
export interface LongOpts {
  axis: Axis;
  bed: number;        // nutzbare Länge der Maschine in dieser Achse (mm)
  start: number;      // Anfang des Fensters auf dem Bett (mm)
  shift: number;      // so weit wird geschoben (mm)
  overlap: number;    // so weit überlappen die Abschnitte auf jeder Seite (mm)
  pins: { x: number; y: number }[]; // Passstifte (Bett, mm)
  pinD: number;       // Stift-Ø
}

export interface Section { n: number; lo: number; hi: number; shift: number }

/** Fenster je Abschnitt in Zeichnungs-Koordinaten entlang der Achse; max = Ende der Fräsbahnen */
/** offene Enden: Rust schickt sie als null (JSON kennt kein Unendlich) */
export const sections = (o: LongOpts, max: number): Section[] =>
  lbNow<{ n: number; lo: number | null; hi: number | null; shift: number }[]>({ op: "sections", o, max })
    .map(s => ({ n: s.n, lo: s.lo ?? -Infinity, hi: s.hi ?? Infinity, shift: s.shift }));

export type LongErr = "shift" | "window" | "minOut" | "pinOut" | "holeOut" | "pinsSame" | "lastOut";
/** Was nicht geht (Fehler) – vor dem Teilen prüfen */
export const checkLong = (o: LongOpts, min: number, max: number): LongErr[] => lbNow({ op: "check", o, min, max });

interface P { x: number; y: number; z: number }
export interface SplitProgram {
  lines: string[];        // ohne Kopf und Fuß
  cuts: number;           // Schnittbewegungen
  entries: number;        // Wiedereintauchen an der Grenze
  firstTool: string;      // Kommentar des ersten Werkzeugs in diesem Abschnitt
  box: { min: number; max: number } | null; // Ausdehnung auf dem Bett entlang der Achse
  /** Schnittpunkte auf dem Bett (für die Prüfung gegen die Stifte), grob */
  trace: P[];
}

/** Was der Teiler nicht kann (kommt in eigenen Fräsprogrammen nicht vor) */
export const unsupported = (lines: string[]): string | null => lbNow<{ bad: string | null }>({ op: "unsupported", lines }).bad;

/** Ausdehnung der Schnitte entlang beider Achsen */
export const cutBounds = (lines: string[]): { x0: number; y0: number; x1: number; y1: number; minZ: number } | null =>
  lbNow<{ b: { x0: number; y0: number; x1: number; y1: number; minZ: number } | null }>({ op: "bounds", lines }).b;

/**
 * Programm eines Abschnitts: nur die Schnitte zwischen lo und hi, um shift verschoben.
 * keepM6: Steuerung mit Werkzeugtabelle – auch das erste Werkzeug wird mit „M6 T<n>“ geholt (sonst fehlt seine Länge)
 */
export const splitProgram = (lines: string[], axis: Axis, sec: Section, safeZ: number, toolPrefix = "Werkzeug:", keepM6 = false): SplitProgram =>
  lbNow({ op: "split", lines, axis, sec, safeZ, toolPrefix, keepM6 });
/** Wo dürfen die Stifte nicht stehen: kommt ein Schnitt näher als Stift- plus Fräser-Radius plus Luft? */
export const pinHits = (trace: P[], pins: { x: number; y: number }[], keep: number): number[] =>
  lbNow({ op: "pinHits", trace, pins: pins.map(p => ({ x: p.x, y: p.y })), keep });

export interface HoleTool { drill: boolean; diameter: number; feed: number; plunge: number; stepZ: number }
/** Löcher (Mitte, Ø) bohren oder mit einem kleineren Fräser in Schraubenlinie fräsen */
export const holeLines = (holes: { x: number; y: number }[], d: number, depth: number, tl: HoleTool, safeZ: number): string[] =>
  lbNow({ op: "holeLines", holes: holes.map(p => ({ x: p.x, y: p.y })), d, depth, tool: tl, safeZ });
