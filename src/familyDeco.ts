/**
 * FAMILIEN-DEKO: mehrere Namen auf einem Stück Deko (Fenster: editor/familyGen.ts). Alle Motive sind für CNC Craft gezeichnet.
 *
 *   branch  Leiste oder Zweig mit dem Familiennamen, darunter je Person ein eigener Anhänger am Faden (Loch über Loch)
 *   joined  Leiste und Motive sind EIN Teil – die Motive hängen fest an der Leiste
 *   tree    ein großer Baum: unten der Familienname, darüber die Namen, kurze Namen oben (dort ist der Baum schmal)
 *
 * Die Anhänger entstehen mit ornament(), die Schrift kommt fertig nachgezeichnet aus dem Fenster.
 * Nur Geometrie (Tests: tests/familyDeco.test.ts). Alles in mm, Y nach oben, Teile liegen schon an ihrem Platz.
 */
import type { MultiPolygon } from "polygon-clipping";
import { type ScoreLine, type XY } from "./nameConnect.ts";

export type FamilyLayout = "branch" | "joined" | "tree";
export const FAMILY_LAYOUTS: FamilyLayout[] = ["branch", "joined", "tree"];
export type FamilyBar = "plain" | "branch";
export const FAMILY_BARS: FamilyBar[] = ["plain", "branch"];
export type FamilyInner = "engrave" | "score";
export const FAMILY_INNERS: FamilyInner[] = ["engrave", "score"];
export type FamilyMotif = "ball" | "star" | "heart" | "bell" | "tree" | "arch" | "egg" | "flower" | "mitten" | "stocking" | "hat" | "snowman";
export const FAMILY_MOTIFS: FamilyMotif[] = ["ball", "star", "heart", "bell", "tree", "arch", "egg", "flower", "mitten", "stocking", "hat", "snowman"];
export const MAX_FAMILY_NAMES = 12;

/** Text-Schlüssel des Motivs */
export const motifKey = (m: FamilyMotif) => (m === "hat" ? "fam.motif.hat" : m === "mitten" || m === "stocking" || m === "snowman" ? "fbx.shape." + m : "orn.shape." + m);

export interface FamilyOptions {
  layout: FamilyLayout;
  motif: FamilyMotif;
  bar: FamilyBar;
  size: number;      // Höhe eines Motivs; beim Baum die Höhe des Baums
  holeD: number;
  inner: FamilyInner;
}

export interface FamilyPart { cut: MultiPolygon; engrave: MultiPolygon; lines: ScoreLine[] }
export interface FamilyResult {
  parts: FamilyPart[];
  threads: [XY, XY][];  // nur Vorschau: Fäden zwischen den Löchern
  error: string;        // Text-Schlüssel, leer = passt
  w: number; h: number;
}
