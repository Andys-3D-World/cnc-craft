/**
 * GEBURTSBUCHSTABE: großer Holz-Buchstabe mit Name, Geburtsdatum und Geburtsdaten (Uhrzeit, Größe, Gewicht …),
 * dazu eigene Bilder und kleine Motive (Fenster: editor/birthLetterGen.ts)
 *
 * Aufteilung im Buchstaben (alles automatisch, danach auf der Zeichenfläche frei verschiebbar):
 *   1. Name: im breitesten waagerechten Streifen, so groß wie möglich (höchstens Namenshöhe), bevorzugt mittig
 *   2. Datum direkt darunter, darunter ein Trenner (Linie – Herz – Linie)
 *   3. eigene Bilder: so groß wie möglich in den freien Flächen
 *   4. Geburtsdaten (Symbol über Text): jeweils dorthin, wo am meisten Abstand zu allem anderen ist
 *   5. kleine Motive (Herzen, Sterne, Blätter …) füllen den restlichen Platz
 * Grundlage ist ein Raster der Buchstabenfläche (Zelle ≈ Höhe/160) mit Summentabelle – damit ist „passt das
 * Rechteck ganz hinein?“ ein schneller Nachschlag. Die Aufteilung rechnet nur Rust (birthletter.rs).
 *
 * Symbole und Motive sind für CNC Craft gezeichnet (einfache Linien, gut zu gravieren); auch sie rechnet nur Rust.
 * Hier nur Typen und Aufrufe (Tests: `npm test`). Alles in mm, Y nach oben.
 */
import type { MultiPolygon } from "polygon-clipping";
import { rustNow } from "./wasm/rustNow.ts";

export type XY = [number, number];
export interface Box { x: number; y: number; w: number; h: number }
export interface Line { pts: XY[]; closed: boolean }

export type IconKind = "clock" | "ruler" | "scale" | "feet";
export const ICON_KINDS: IconKind[] = ["clock", "ruler", "scale", "feet"];
export type MotifKind = "heart" | "star" | "leaf" | "flower" | "butterfly";
export const MOTIF_KINDS: MotifKind[] = ["heart", "star", "leaf", "flower", "butterfly"];

// ---------------------------------------------------------------------------------------------------
// Aufteilung
// ---------------------------------------------------------------------------------------------------

export interface LayoutInput {
  letter: MultiPolygon;          // Buchstabe in mm (fertige Größe)
  height: number;                // Höhe des Buchstabens (mm)
  margin: number;                // Abstand zum Rand (mm)
  nameRatio: number;             // Name: Breite/Höhe (0 = kein Name)
  nameSize: number;              // höchste Namenshöhe in % der Buchstabenhöhe
  dateRatio: number;             // Datum: Breite/Höhe (0 = kein Datum)
  dateSize: number;              // Datumshöhe in % der Buchstabenhöhe
  infos: { w: number; h: number }[]; // Geburtsdaten-Kästchen (Symbol + Text), fertige Größe in mm
  images: number[];              // eigene Bilder: Seitenverhältnis Höhe/Breite
  imageMax: number;              // größte Bildseite in % der Buchstabenhöhe
  motifs: number;                // so viele kleine Motive wie möglich, höchstens
  motifSize: number;             // Größe der Motive (mm)
}

export interface Layout {
  name: Box | null; date: Box | null; divider: Box | null;
  infos: (Box | null)[]; images: (Box | null)[]; motifs: Box[];
  warnings: string[];
}

/** gerechnet wird nur in Rust (birthletter.rs, als WebAssembly); ohne Antwort ein Fehler */
function linesNow(args: Record<string, unknown>): Line[] {
  const r = rustNow<Line[]>("birth_lines", JSON.parse(JSON.stringify(args)));
  if (!Array.isArray(r)) throw new Error(`birth letter ${String(args.op)}: no answer from Rust (WebAssembly)`);
  return r;
}

/** Symbol (Geburtsdaten) oder Motiv im Feld 0 … 1 */
export const iconLines = (kind: IconKind | MotifKind): Line[] => linesNow({ op: "icon", kind });

/** Trenner unter dem Datum: Linie – Herz – Linie, im Feld w × h */
export const dividerLines = (w: number, h: number): Line[] => linesNow({ op: "divider", w, h });

/** Linien ins Rechteck b setzen (Feld 0 … 1 → b) */
export const fitLines = (lines: Line[], b: Box): Line[] => linesNow({ op: "fit", lines, b });
