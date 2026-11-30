/**
 * BEFEHLSZEILE – nur Lesen der Eingabe, ohne Oberfläche (mit `npm test` prüfbar). Die Zeile selbst: cmdLine.ts
 *
 * Punkte (Zahlen in der eingestellten Einheit, gerechnet und mit Einheit wie bei den Feldern an der Maus):
 *   100,50      absolut (X,Y) – wie unten in der Statuszeile
 *   100;50      dasselbe; mit Semikolon darf das Komma die Dezimalstelle sein: 12,5;7,5
 *   100 50      dasselbe mit Leerzeichen
 *   @30,0       relativ zum letzten Punkt
 *   @100<45     relativ: 100 lang unter 45° (0° = rechts, gegen den Uhrzeigersinn)
 *   100<45      absolut polar vom Nullpunkt der Zeichnung
 *   80          80 weiter in Richtung Maus (nur wenn es einen letzten Punkt gibt)
 *
 * Befehle: englische Kurzformen wie in vielen CAD-Programmen (L, REC, C …), Groß-/Kleinschreibung egal.
 */
import { cmdLineNow } from "./inputsOnly.ts";

export interface XY { x: number; y: number }

export type CmdName =
  | "line" | "rect" | "circle" | "ellipse" | "polygon" | "star" | "slot" | "ring" | "arc" | "arcCenter" | "text" | "measure"
  | "move" | "copy" | "rotate" | "erase" | "undo" | "redo" | "offset" | "corner" | "chamfer" | "extend" | "extrude" | "body" | "join" | "explode" | "stretch" | "scale" | "ortho" | "trim" | "mirror" | "zoom" | "select" | "help";

const ALIASES: Record<string, CmdName> = {
  l: "line", line: "line", pl: "line", pline: "line",
  rec: "rect", rect: "rect", rectangle: "rect", rectang: "rect",
  c: "circle", ci: "circle", circle: "circle",
  el: "ellipse", ellipse: "ellipse",
  pol: "polygon", polygon: "polygon",
  star: "star", slot: "slot", ring: "ring", donut: "ring",
  a: "arc", arc: "arc", arcc: "arcCenter", arccenter: "arcCenter",
  t: "text", text: "text", dt: "text", mtext: "text",
  di: "measure", dist: "measure", measure: "measure",
  m: "move", move: "move",
  co: "copy", cp: "copy", copy: "copy",
  ro: "rotate", rotate: "rotate",
  e: "erase", erase: "erase", del: "erase", delete: "erase",
  u: "undo", undo: "undo", redo: "redo",
  o: "offset", offset: "offset",
  f: "corner", fillet: "corner", cha: "chamfer", chamfer: "chamfer",
  ex: "extend", extend: "extend",
  ext: "extrude", extrude: "extrude", body: "body", bodies: "body",
  j: "join", join: "join", x: "explode", explode: "explode", s: "stretch", stretch: "stretch",
  sc: "scale", scale: "scale", ortho: "ortho",
  tr: "trim", trim: "trim",
  mi: "mirror", mirror: "mirror",
  z: "zoom", zoom: "zoom",
  v: "select", select: "select",
  "?": "help", help: "help"
};

/** Befehlswort -> Befehl (null = unbekannt). Ein vorangestellter Unterstrich ist erlaubt (_LINE) */
export const parseCommand = (word: string): CmdName | null => cmdLineNow(word, null, null, false).command as CmdName | null;

/** Bedingungen (Werkzeug „Bedingung“): Wort -> Art, null = kein Bedingungs-Wort */
export type ConWord = "h" | "v" | "par" | "perp" | "eq" | "len" | "ang" | "coin" | "on" | "fix" | "tan" | "conc";
export const parseConKind = (word: string): ConWord | null => cmdLineNow(word, null, null, false).con as ConWord | null;

/** Alle Kurzformen eines Befehls (für die Hilfe) */
export function aliasesOf(cmd: CmdName): string[] {
  return Object.keys(ALIASES).filter(k => ALIASES[k] === cmd).map(k => k.toUpperCase());
}

/**
 * Getippten Punkt lesen. Ergebnis in Millimetern, null = kein Punkt.
 * last: letzter Punkt (mm) für @ und reine Längen; mouseDir: Richtung zur Maus (Bogenmaß) für reine Längen
 */
export const parsePoint = (text: string, last: XY | null, mouseDir: number | null, inch: boolean): XY | null => cmdLineNow(text, last, mouseDir, inch).point;
