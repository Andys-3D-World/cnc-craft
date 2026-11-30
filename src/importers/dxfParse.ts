/**
 * DXF-LESER ohne Texte (Zwilling in Rust: src-tauri/src/importdxf.rs; die Texte macht dxfImport.ts)
 * DXF-IMPORT (AutoCAD, Fusion 360, FreeCAD, LibreCAD, QCAD, SolidWorks, Inkscape ...)
 *
 * Unterstützt (2D, ASCII-DXF):
 *   LINE, ARC, CIRCLE, ELLIPSE, LWPOLYLINE (mit Bögen/"Bulge"), POLYLINE/VERTEX,
 *   SPLINE (NURBS, auch über Stützpunkte), INSERT (Blöcke, auch verschachtelt,
 *   mit Skalierung/Drehung/Reihen), TEXT/MTEXT (werden in Konturen umgewandelt),
 *   SOLID/TRACE (Umriss), POINT wird ignoriert.
 * Einheiten aus $INSUNITS (mm, cm, m, Zoll, Fuß). Ohne Angabe: mm.
 * Einzelne Linien/Bögen werden danach automatisch zu geschlossenen Konturen verbunden.
 */
import { readNow } from "./importRust.ts";
import { type ImportResult } from "./common.ts";

/** Was der DXF-Leser findet (ohne Texte): Formen, Einheit ($INSUNITS) und Anzahl je Objekt-Art, gelesen und übersprungen */
export type DxfParsed = Pick<ImportResult, "paths" | "circles" | "texts"> & {
  binary: boolean; units: number; counts: [string, number][]; skipped: [string, number][];
};

export const UNITS_TO_MM: Record<number, [number, string]> = {
  0: [1, "dxf.unit.none"], 1: [25.4, "dxf.unit.inch"], 2: [304.8, "dxf.unit.feet"], 4: [1, "mm"],
  5: [10, "cm"], 6: [1000, "m"], 8: [0.0000254, "µin"], 9: [0.0254, "mil"], 10: [914.4, "yd"],
  13: [0.001, "µm"], 14: [100, "dm"]
};

/** DXF lesen – nur in Rust (src-tauri/src/importdxf.rs, sofort als WebAssembly) */
export const dxfParse = (text: string): DxfParsed => readNow("import_dxf_now", { text });

// ---------------------------------------------------------------------
