/**
 * DOGBONES – gerechnet nur in Rust (src-tauri/src/editops.rs, add_dogbones); das Fenster ist dogbone.ts.
 */
import type { Pt } from "../shapeTransform.ts";
import { rustNow } from "../wasm/rustNow.ts";

export type BoneKind = "dogbone" | "tbone";
export interface BoneOptions {
  kind: BoneKind;
  tside: "long" | "short"; // T-Bone: Kreis in der längeren oder kürzeren Kante
  radius: number;          // Fräser-Radius (mm)
  extra: number;           // Zuschlag auf den Radius (mm)
  maxAngle: number;        // nur Ecken bis zu diesem Winkel (°)
  minEdge: number;         // beide Kanten mindestens so lang (mm)
}

export interface BoneResult {
  shapes: any[];                      // geänderte Kopien (gleiche IDs wie die Originale)
  marks: { c: Pt; r: number }[];      // eingefügte Kreise (für Vorschau und Prüfung)
  corners: number;
  tight: number;                      // Ecke erkannt, aber Kante zu kurz für den Kreis
}

/** Dogbones setzen – rechnet nur Rust (editops.rs, sofort als WebAssembly); die Formen kommen ganz zurück */
export function addDogbones(src: any[], o: BoneOptions): BoneResult {
  const r = rustNow<BoneResult>("dogbone_check", { src, o, full: true });
  if (!r || !Array.isArray(r.shapes)) throw new Error("dogbone_check: Rust (WebAssembly) is not available");
  return r;
}
