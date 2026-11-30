/**
 * 3D-MODELL AUTOMATISCH ZERLEGEN (3D-Import → „Automatisch zerlegen“)
 *
 * Aus einem Bauteil, das von oben (Blickrichtung) gefräst wird, werden Fräs-Formen:
 *  - Umriss          → Ausschneiden (außen), volle Stärke
 *  - Durchgangslöcher → Innen, volle Stärke
 *  - Vertiefungen     → Tasche mit der Tiefe ihres Bodens (auch mehrere Stufen ineinander)
 * So geht es:
 *  1. Böden finden: waagerechte, nach oben zeigende Dreiecke zwischen Ober- und Unterseite → Höhen
 *  2. Knapp über jedem Boden schneiden: jedes Loch im Schnitt, unter dem knapp unter dem Boden Material ist,
 *     ist eine Tasche bis zu diesem Boden
 *  3. Knapp über der Unterseite schneiden: Außenkonturen = Umriss, Löcher = Durchgangslöcher
 * Nicht erkannt: Schrägen/Rundungen (Fasen, Radien), Stufen am Außenrand, Hinterschnitte.
 */
import { stlRun, type WeldedMesh, type ViewCoords, type Pt } from "./stlMesh.ts";

export type FeatureKind = "outside" | "inside" | "pocket";
export interface MeshFeature { kind: FeatureKind; depth: number; points: Pt[] }
export interface FeatureResult {
  features: MeshFeature[];
  thickness: number;
  steps: number;      // Stufen am Außenrand (nicht als Tasche erkannt)
  fromBelow: number;  // Löcher nur von unten (nicht durchgehend) – übergangen
  open: number;       // offene Linien (Modell undicht)
  minU: number; minV: number; maxU: number; maxV: number;
}

export function recognizeFeatures(mesh: WeldedMesh, vc: ViewCoords): FeatureResult {
  // nur Rust (stlslice.rs, Sitzung in der WebAssembly-Datei); leere Ränder kommen als null (JSON kennt kein Unendlich)
  const r = stlRun<any>(mesh, { op: "features", view: vc.view });
  return { ...r, minU: r.minU ?? Infinity, minV: r.minV ?? Infinity, maxU: r.maxU ?? -Infinity, maxV: r.maxV ?? -Infinity };
}
