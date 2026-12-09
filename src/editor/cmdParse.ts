/**
 * BEFEHLSZEILE – nur Lesen der Eingabe, ohne Oberfläche. Die Zeile selbst: src-ui/cmdl.rs
 * (ruft inputs.rs direkt); hier nur noch Arten und Typen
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

export interface XY { x: number; y: number }

export type CmdName =
  | "line" | "rect" | "circle" | "ellipse" | "polygon" | "star" | "slot" | "ring" | "arc" | "arcCenter" | "text" | "measure"
  | "move" | "copy" | "rotate" | "erase" | "undo" | "redo" | "offset" | "corner" | "chamfer" | "extend" | "extrude" | "body" | "join" | "explode" | "stretch" | "scale" | "ortho" | "trim" | "mirror" | "zoom" | "select" | "help";

/** Bedingungen (Werkzeug „Bedingung“): Wort -> Art, null = kein Bedingungs-Wort */
export type ConWord = "h" | "v" | "par" | "perp" | "eq" | "len" | "ang" | "coin" | "on" | "fix" | "tan" | "conc";
