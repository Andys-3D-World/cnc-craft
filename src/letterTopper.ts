/**
 * BUCHSTABEN-STECKER-GENERATOR: Buchstaben, Zahlen oder kurze Texte in einem Zierrahmen – mit Stab zum Reinstecken
 * (Torte, Blumentopf), Loch zum Aufhängen oder zwei Löchern für eine Girlande (Fenster: editor/letterTopperGen.ts)
 *
 * Rahmen: Oval, Kreis, Rechteck (runde Ecken), Sechseck, Herz – Rand glatt, gewellt, mit Perlen (Wellen mit kleinen
 * Löchern) oder doppelt (Gravurlinie in der Mitte des Rings). Alles für CNC Craft gezeichnet.
 * Das Zeichen wird so groß gesetzt, dass es oben/unten (bzw. links/rechts) ein Stück in den Ring hineinragt – so hängt
 * es fest am Rahmen und alles ist ein Teil. Was trotzdem lose bliebe, fällt weg (dropped, das Fenster sagt es).
 * Einzellinien-Schriften werden zu Stegen mit runden Enden verdickt.
 *
 * Gerechnet nur in Rust (lettertopper.rs); hier stehen die Einstellungen. Alles in mm, Y nach oben; Rahmen-Mitte bei x = 0.
 */
import type { MultiPolygon } from "polygon-clipping";
import type { ScoreLine } from "./nameConnect.ts";

export type TopperShape = "oval" | "circle" | "square" | "hexagon" | "heart";
export const TOPPER_SHAPES: TopperShape[] = ["oval", "circle", "square", "hexagon", "heart"];
export type TopperEdge = "plain" | "scallop" | "beads" | "double";
export const TOPPER_EDGES: TopperEdge[] = ["plain", "scallop", "beads", "double"];
export type TopperMount = "stick" | "hole" | "garland" | "none";
export const TOPPER_MOUNTS: TopperMount[] = ["stick", "hole", "garland", "none"];

export interface TopperOptions {
  shape: TopperShape;
  edge: TopperEdge;
  w: number; h: number; // Rahmen außen (mm); Kreis/Sechseck/Herz nehmen nur die Höhe
  ring: number;         // Breite des Rings (mm)
  mount: TopperMount;
  stickW: number; stickL: number; // Stab: Breite und Länge unter dem Rahmen
  holeD: number;        // Loch-Ø (Aufhänger, Girlande)
  thicken: number;      // Fettung des Zeichens (mm)
}

export interface TopperResult { cut: MultiPolygon; lines: ScoreLine[]; pieces: number; dropped: number; w: number; h: number }
