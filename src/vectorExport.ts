/**
 * VEKTOR-EXPORT: Zeichnung als SVG, DXF, PDF oder PLT (HPGL) speichern
 *
 * Eingabe sind neutrale Elemente in MILLIMETERN mit Y nach OBEN (wie an der Maschine) – das Umwandeln der Formen
 * macht ui/exportMenu.ts. Geschrieben wird nur in Rust (src-tauri/src/vexport.rs, sofort als WebAssembly).
 *
 * Linienzüge aus vielen Punkten (Löcher aus Generatoren, nachgezeichnete Formen, Text) werden vorher zusammengefasst
 * (curveItems): runde Löcher werden ein echter Kreis, Rundungen echte Bögen im selben Pfad – die Kontur bleibt ein Element.
 *
 *   SVG:  Größe in mm (width/height + viewBox in mm), je Ebene eine Inkscape-Ebene, Gruppen bleiben Gruppen,
 *         Bilder werden eingebettet. Y wird umgedreht (SVG zeigt nach unten).
 *   DXF:  R12 (AC1009, ASCII), mm. LINE, ARC, CIRCLE und POLYLINE/VERTEX mit Wölbung (R12 kennt noch kein LWPOLYLINE).
 *         Je Ebene eine DXF-Ebene. Bilder gehen nicht – werden übersprungen und gezählt.
 *   PDF:  eine Seite in Bildgröße, Linien 0,1 mm. Bilder werden übersprungen.
 *   PLT:  HPGL, 40 Einheiten = 1 mm, je Ebene ein Stift (SP1, SP2 …). Bögen/Kreise als kurze Geraden.
 */

import { rustNow } from "./wasm/rustNow.ts";

export interface XY { x: number; y: number; }

interface Base { layer: string; color: string; group?: string; name?: string }
export type ExpItem =
  /** bulges[i]: Wölbung von pts[i] zum nächsten Punkt (0 = Gerade, tan(Winkel/4), + = gegen den Uhrzeigersinn) */
  | (Base & { kind: "path"; pts: XY[]; closed: boolean; bulges?: number[] })
  | (Base & { kind: "circle"; cx: number; cy: number; r: number })
  /** start/sweep in Bogenmaß, sweep > 0 = gegen den Uhrzeigersinn */
  | (Base & { kind: "arc"; cx: number; cy: number; r: number; start: number; sweep: number })
  /** Ecken: unten links, unten rechts, oben rechts, oben links */
  | (Base & { kind: "image"; corners: [XY, XY, XY, XY]; src: string });

export interface ExpBounds { minX: number; minY: number; maxX: number; maxY: number }
export interface ExpResult { data: string; skippedImages: number }

function expNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("vexport_parts", args);
  if (r === null) throw new Error(`vexport_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}

/** Linienzüge aus vielen Punkten zu Kreisen und Bögen zusammenfassen (tol = größte Abweichung, mm) */
export const curveItems = (items: ExpItem[], tol = 0.02): ExpItem[] => expNow({ op: "curve", items, tol });

/** Rahmen aller Elemente (mm); null = nichts */
export const exportBounds = (items: ExpItem[]): ExpBounds | null => expNow<{ b: ExpBounds | null }>({ op: "bounds", items }).b;

const write = (format: string) => (items: ExpItem[]): ExpResult => expNow({ op: "write", format, items });
/** SVG (Linien 0,1 mm) */
export const toSvg = write("svg");
/** DXF R12 */
export const toDxf = write("dxf");
/** PDF (Linien 0,1 mm) */
export const toPdf = write("pdf");
/** HPGL, 40 Einheiten = 1 mm */
export const toHpgl = write("plt");
export const HPGL_PER_MM = 40;

/** DXF-Farbe (ACI) zu einer Hex-Farbe */
export const aciColor = (hex: string): number => expNow({ op: "aci", hex });
/** gültiger DXF-Ebenenname (ohne Umlaute, höchstens 31 Zeichen, leer = "0") */
export const dxfLayerName = (name: string): string => expNow({ op: "layerName", name });
