/**
 * VOGELHAUS-GENERATOR: Nistkasten aus flachen Platten zum Lasern oder Fräsen (Fenster: editor/birdhouseGen.ts)
 *
 * Die Platten rechnet nur noch Rust (src-tauri/src/birdhouse.rs – in der App und als WebAssembly). Hier bleiben die
 * Einstellungen, Auswahllisten und die Maße, mit denen die Tests Rusts Platten nachmessen. So baut Rust das Haus:
 *
 * Platten: Vorderwand (Giebel) mit Einflugloch, Rückwand (Giebel), zwei Seitenwände, Boden, Satteldach aus zwei Teilen.
 * Wände und Boden greifen mit Fingerzinken ineinander – nach denselben Regeln wie der Box-Generator (box.ts):
 *   vorne/hinten besitzen die Eck-Würfel, Seitenwände und Boden sind dort zurückgesetzt.
 * Das Dach liegt auf den Giebeln und auf der äußeren Oberkante der Seitenwände. Steckdach (roofTabs): auf den
 * Giebelschrägen stehen Zapfen, die durch Schlitze in den Dachhälften greifen – dann hält das Dach ohne Leim.
 * Am First ist die linke Dachhälfte länger und deckt die Stirnseite der rechten ab (Schnitte bleiben rechtwinklig).
 * Die Traufkante (unten am Dach) kann verziert sein: Bögen, Zacken, Zähne, Wellen, Blätter, Bögen mit Löchern.
 *
 * Reinigungsklappe (door): die Front ist dann eine lose Klappe zwischen den Seitenwänden, etwas nach hinten versetzt.
 * Oben hält sie ein Stift (Nagel/Draht) durch beide Seitenwände – unten schwenkt sie auf; ein zweiter Stift unten
 * sichert sie. Die Löcher in den Seitenwänden kommen aus dem Laser, die in der Klappen-Kante bohrt man von Hand.
 *
 * Anhänger (kind = "ornament"): kleines Vogelhaus zum Aufhängen (Weihnachtsbaum, Fenster). Ohne Boden stecken die Wände
 * mit Zapfen in einer Grundplatte (viele Formen). Statt der überlappenden Dachhälften steht auf dem First eine Platte
 * mit Aufhänger (Ring, Herz, Stern, Krone …); sie steckt in Schlitzen der Giebel und die beiden gleich langen
 * Dachhälften lehnen links und rechts daran. Einflugloch in vielen Formen, auf Wunsch mit aufgeklebtem Zierrahmen.
 * Alle Formen sind selbst gezeichnet (keine fremden Vorlagen).
 *
 * Lage im Raum wie beim Box-Generator: X = Breite, Y = Tiefe (0 = vorne), Z = Höhe (0 = unten).
 * Alle Maße in mm. Nur Geometrie – keine Oberfläche (Tests: `npm test`).
 */
import type { Place, V3 } from "./box.ts";

export interface BirdhouseOptions {
  w: number; d: number; h: number; // Innenmaße: Breite, Tiefe, Höhe vom Boden bis zur Traufe (Oberkante Seitenwand)
  t: number;                       // Materialstärke
  finger: number;                  // gewünschte Fingerbreite
  kerf: number;                    // Schnittspalt
  pitch: number;                   // Dachneigung in Grad (20 … 60)
  overhang: number;                // Dachüberstand rundum (waagerecht gemessen)
  hole: number;                    // Einflugloch Ø (Anhänger: Breite der Form)
  perch: boolean;                  // Loch für eine Sitzstange unter dem Einflugloch
  drain: boolean;                  // Abflusslöcher im Boden
  vent: boolean;                   // Lüftungslöcher oben in den Seitenwänden
  hang: boolean;                   // Löcher zum Aufhängen im Dachüberstand vorne und hinten am First
  door: boolean;                   // Front als Reinigungsklappe auf Stiften
  roofTabs?: boolean;              // Steckdach: Zapfen auf den Giebelschrägen, Schlitze im Dach
  roofEdge?: RoofEdge;             // Verzierung der Traufkante
  edgeCount?: number;              // so oft wiederholt sich das Muster an der Traufe (0 = automatisch)
  kind?: BirdKind;                 // Nistkasten (Standard) oder Anhänger
  hanger?: Hanger;                 // Anhänger: Aufhänger auf dem First
  entrance?: Entrance;             // Anhänger: Form des Einfluglochs
  frame?: boolean;                 // Anhänger: Zierrahmen um das Einflugloch
  base?: BaseShape;                // Anhänger: Grundplatte (none = Boden mit Fingerzinken wie beim Nistkasten)
  baseMargin?: number;             // Anhänger: so weit steht die Grundplatte rundum über
}

export type BirdKind = "nest" | "ornament";
export type Hanger = "ring" | "arch" | "point" | "heart" | "star" | "crown" | "wings" | "tree" | "none";
export type Entrance = "circle" | "arch" | "heart" | "square" | "triangle" | "pentagon" | "star" | "diamond" | "flower" | "leaf" | "tree" | "clover" | "none";
export type BaseShape = "rect" | "round" | "oval" | "wave" | "circle" | "flower" | "rosette" | "notched" | "concave" | "none";
export type RoofEdge = "plain" | "scallops" | "points" | "teeth" | "waves" | "petals" | "holes";
export const HANGERS: Hanger[] = ["ring", "arch", "point", "heart", "star", "crown", "wings", "tree", "none"];
export const ENTRANCES: Entrance[] = ["circle", "arch", "heart", "square", "triangle", "pentagon", "star", "diamond", "flower", "leaf", "tree", "clover", "none"];
export const BASES: BaseShape[] = ["rect", "round", "oval", "wave", "circle", "flower", "rosette", "notched", "concave", "none"];
export const ROOF_EDGES: RoofEdge[] = ["plain", "scallops", "points", "teeth", "waves", "petals", "holes"];

/** Übliche Einflugloch-Größen (mm) */
export const HOLE_SIZES = [26, 28, 32, 34, 45];

export type BirdPart = "front" | "back" | "left" | "right" | "bottom" | "roofL" | "roofR" | "door" | "hanger" | "frame" | "base";
type Pt = { x: number; y: number };
export interface BirdPanel { name: BirdPart; w: number; h: number; pts: Pt[]; holes?: Pt[][]; at?: Place }

/** Warum es nicht geht: "" = alles gut */
export type BirdProblem = "" | "small" | "holeWide" | "holeLow";

/** Abgeleitete Maße: Außenbreite W, Außentiefe D, Traufhöhe Hs, Firsthöhe Zr, Versatz der Klappe s */
export function birdDims(o: BirdhouseOptions) {
  const t = Math.max(0.5, o.t);
  const a = (Math.max(15, Math.min(65, o.pitch)) * Math.PI) / 180;
  const s = o.door && o.kind !== "ornament" ? Math.max(4, t) : 0; // Klappe sitzt so weit hinter der Vorderkante der Seitenwände
  const W = o.w + 2 * t, D = o.d + 2 * t + s, Hs = o.h + t;
  const Zr = Hs + (W / 2) * Math.tan(a);
  const ov = Math.max(0, o.overhang);
  const pinD = Math.max(1.5, Math.min(4, t * 0.6));     // Stifte der Klappe (Nagel/Draht)
  return { t, a, s, W, D, Hs, Zr, ov, pinD };
}

/** Lage des Einfluglochs (Mitte über dem Boden außen, Radius) und der Sitzstange */
export function holeSpot(o: BirdhouseOptions) {
  const { t, Hs } = birdDims(o), r = Math.max(5, o.hole / 2);
  const zc = Hs - r - Math.max(10, t + 4);             // knapp unter der Traufe – Platz für das Nest darunter
  const zp = zc - r - 12;                              // Sitzstange 12 mm unter dem Loch
  return { r, zc, zp, floor: zc - r - t };             // floor: Unterkante Loch über der Oberseite des Bodens
}

/** Punkt (x, y) einer Platte in Tiefe s (0 … t) im Raum */
export function worldPt(at: Place, x: number, y: number, s: number): V3 {
  return [0, 1, 2].map(k => at.o[k] + at.u[k] * x + at.v[k] * y + at.n[k] * s) as V3;
}
