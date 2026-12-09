/**
 * KLEINE TEILE: Etikett, Schlüsselanhänger, Fotorahmen. Die Teile und das Verteilen aufs Bett rechnet nur Rust
 * (src-tauri/src/smallparts.rs); hier bleiben Typen und Auswahllisten. Alles in mm, Y nach oben, Mitte bei (0, 0).
 */
import type { MultiPolygon } from "polygon-clipping";
import { rustNow } from "./wasm/rustNow.ts";

export interface PartBox { x0: number; y0: number; x1: number; y1: number }
export interface SmallPart { cut: MultiPolygon; textBox: PartBox | null; key: string }
export interface SmallResult { parts: SmallPart[]; warnings: string[] }

// ---------------- Etikett ----------------
export interface LabelOptions { width: number; height: number; radius: number; holeD: number; holes: 0 | 1 | 2 }

// ---------------- Schlüsselanhänger ----------------
export type KeyShape = "round" | "pill" | "rect";
export const KEY_SHAPES: KeyShape[] = ["pill", "round", "rect"];
export interface KeychainOptions { shape: KeyShape; width: number; height: number; holeD: number; ring: number }

// ---------------- Fotorahmen ----------------
export type FrameStyle = "plain" | "rounded" | "scallop";
export const FRAME_STYLES: FrameStyle[] = ["plain", "rounded", "scallop"];
export interface FrameOptions { photoW: number; photoH: number; border: number; overlap: number; clear: number; style: FrameStyle; hanger: boolean }

export interface Box { x0: number; y0: number; x1: number; y1: number }

let warned = false;
/**
 * Teile aufs Bett legen: nebeneinander, mittig, zu breite Reihen umbrechen (erste Reihe oben). Rückgabe: linke untere Ecke
 * je Teil in mm. Rechnet nur Rust (row_layout in smallparts.rs); ohne brauchbare Antwort null – dann wird nichts aufs Bett gelegt.
 */
export function rowLayout(parts: Box[], bedW: number, bedH: number, gap = 5, margin = 5): { x: number; y: number }[] | null {
  const r = rustNow<{ x: number; y: number }[]>("genhelp_parts", { op: "rowLayout", parts: parts.map(b => ({ x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 })), bedW, bedH, gap, margin });
  if (Array.isArray(r) && r.length === parts.length) return r;
  if (!warned) { warned = true; console.warn("rowLayout: no usable answer from Rust (WebAssembly)"); }
  return null;
}
