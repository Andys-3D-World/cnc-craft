/**
 * WEIHNACHTSSCHMUCK-GENERATOR: Anhänger mit Namen zum Lasern oder Fräsen (Fenster: editor/ornamentGen.ts)
 *
 * Formen: Kugel (mit Kappe), Stern (5 … 12 Zacken), Tannenbaum, Glocke, Herz, Schneeflocke – alle für CNC Craft
 * gezeichnet. Jede Form hat ein Textfeld (Rechteck, das sicher in der Form liegt); der Name wird hineingesetzt:
 * gravieren, ausschneiden (wie eine Schablone), im Band (Fenster ausgeschnitten, die Buchstaben bleiben stehen und
 * hängen an einem Steg auf der Grundlinie), als Linie gravieren oder als eigenes Teil zum Aufkleben.
 * Aufhänger: Loch (so weit oben, wie es mit Rand hineinpasst), Ring oben oder keiner. Auf Wunsch eine Zierlinie
 * innen am Rand entlang und Verzierung: kleine Motive (Sterne, Schneeflocken, Bäume, Herzen, Punkte), die im freien
 * Platz um den Namen ausgeschnitten werden – mit Steg dazwischen, damit alles ein Teil bleibt.
 *
 * Die Schrift kommt fertig als Fläche (bzw. Linien bei Einzellinien-Schriften) aus dem Fenster. Gerechnet wird nur in
 * Rust (ornament.rs): der ganze Anhänger über ornament_check, einzelne Helfer über ornament_parts (unten).
 * Hier bleiben Arten, Listen und Einzeiler. Alles in mm, Y nach oben; Form unten bei y = 0, Mitte bei x = 0.
 */
import type { MultiPolygon } from "polygon-clipping";
import { type ScoreLine, type XY } from "./nameConnect.ts";
import { type SceneKind } from "./landscape.ts";
import { rustNow } from "./wasm/rustNow.ts";
import { SEASON_SHAPES, SEASON_MOTIFS, SEASON_TOPPERS, type SeasonShape, type SeasonMotif, type SeasonTopper } from "./seasonShapes.ts";

export type OrnamentShape = "ball" | "star" | "tree" | "bell" | "heart" | "snowflake" | "arch" | SeasonShape;
export const ORNAMENT_SHAPES: OrnamentShape[] = ["ball", "star", "tree", "bell", "heart", "snowflake", "arch", ...SEASON_SHAPES];
export type OrnamentHanger = "hole" | "ring" | "none";
export type OrnamentInner = "engrave" | "cut" | "band" | "score" | "layer";
export type OrnamentTopper = "none" | "antlers" | "bow" | "cap" | SeasonTopper;
export const ORNAMENT_TOPPERS: OrnamentTopper[] = ["none", "antlers", "bow", "cap", ...SEASON_TOPPERS];
export type OrnamentDeco = "none" | "stars" | "flakes" | "trees" | "hearts" | "dots" | "mixed" | SeasonMotif;
export const ORNAMENT_DECOS: OrnamentDeco[] = ["none", "stars", "flakes", "trees", "hearts", "dots", "mixed", ...SEASON_MOTIFS];

export interface OrnamentOptions {
  shape: OrnamentShape;
  size: number;       // Höhe der Form ohne Ring (mm)
  points: number;     // Zacken beim Stern (5 … 12)
  hanger: OrnamentHanger;
  holeD: number;      // Loch-Ø (mm)
  inner: OrnamentInner;
  textSize: number;   // Schriftgröße in % des Textfelds (20 … 100)
  border: boolean;    // Zierlinie innen am Rand
  deco: OrnamentDeco; // ausgeschnittene Motive um den Namen
  vertical?: boolean; // Name senkrecht (von unten nach oben zu lesen)
  layers?: 1 | 2 | 3; // 2 = Rahmen-Schicht vorn + Grundplatte dahinter, 3 = nur der Rahmen (Scherenschnitt)
  topper?: OrnamentTopper; // Aufsatz oben: Geweih, Schleife, Kappe
  scene?: SceneKind;  // zwei Schichten: Landschaft unten im Rahmen
  seed?: number;      // Zufall der Landschaft
  textLines?: number; // Anzahl Textzeilen (hilft, die Grundlinien zu finden)
  customArea?: MultiPolygon; // eigene Form (statt shape), z. B. aus der Auswahl auf dem Bett
}

/** Schrift, wie sie aus dem Fenster kommt (beliebige Größe/Lage – wird ins Textfeld eingepasst) */
export interface OrnamentText { area: MultiPolygon; lines: ScoreLine[] }

export interface Box { x0: number; y0: number; x1: number; y1: number }

export interface OrnamentBody { body: MultiPolygon; hole: MultiPolygon; textBox: Box; holeAt?: XY; holeR: number }

export interface OrnamentResult {
  cut: MultiPolygon;     // Außenkontur (+ Loch, + ausgeschnittene Buchstaben)
  engrave: MultiPolygon; // Schrift als Fläche gravieren
  top: MultiPolygon;     // Schrift als eigenes Teil
  lines: ScoreLine[];    // Gravurlinien auf der Form (Zierlinie, Schrift als Linie)
  pieces: number; w: number; h: number;
  dropped: number;       // Name im Band: so viele lose Teilchen fallen weg (z. B. i-Punkte)
  // zwei Schichten: cut/engrave/lines = Rahmen vorn; die Grundplatte dahinter:
  back: MultiPolygon; backEngrave: MultiPolygon; backLines: ScoreLine[];
}

/** Abstand vom Loch zum Rand */
export const holeMargin = (r: number) => Math.max(1.5, r * 0.8);

/** Motivgröße und Steg (Material zwischen den Motiven und zum Rand) */
export const decoSize = (o: OrnamentOptions) => ({ s: Math.max(4, o.size * 0.11), web: Math.max(1.5, o.size * 0.025) });

// ---------- Helfer, die Rust rechnet (ornament.rs, sofort als WebAssembly) ----------

function orn<T>(op: string, args: Record<string, unknown>): T {
  const r = rustNow<T>("ornament_parts", { op, ...args });
  if (r === null || r === undefined) throw new Error(`ornament_parts ${op}: Rust (WebAssembly) is not available`);
  return r;
}

/** Form, Loch und Textfeld eines Anhängers (ohne Schrift und Verzierung) */
export function ornamentBody(o: OrnamentOptions): OrnamentBody {
  return orn<OrnamentBody>("ornamentBody", { o });
}

/** Schrift gleichmäßig ins Textfeld einpassen (mittig), Größe in % */
export function fitText(text: OrnamentText, box: Box, pct = 100): OrnamentText {
  return orn<OrnamentText>("fitText", { text, box, pct });
}

/** Rechteck mit runden Ecken (nur Außenkontur) */
export function roundRect(x0: number, y0: number, x1: number, y1: number, r: number): MultiPolygon {
  return orn<MultiPolygon>("roundRect", { x0, y0, x1, y1, r });
}

/** Grundlinien der Zeilen einer Schrift-Fläche (count = so viele Zeilen erwartet, 0 = selbst finden) */
export function lineBaselines(m: MultiPolygon, count = 0): number[] {
  return orn<number[]>("lineBaselines", { m, count });
}

/** Kleines Motiv zum Ausschneiden, Mitte (cx, cy), passt in einen Kreis mit Ø s */
export function motif(kind: OrnamentDeco, cx: number, cy: number, s: number): MultiPolygon {
  return orn<MultiPolygon>("motif", { kind, cx, cy, s });
}
