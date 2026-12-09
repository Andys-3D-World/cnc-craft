/**
 * FLÄCHENMUSTER (Zier-Fräsen, Laser-Gravur): eine Fläche mit Linien oder Punkten füllen – gerechnet
 * in Rust (src-tauri/src/deco.rs, Tests: tests/deco.test.ts). Koordinaten in mm. Die Fläche ist alles, was von einer ungeraden Zahl Konturen umschlossen ist
 * (Löcher bleiben frei). inset = Abstand vom Rand (mindestens der Fräser-Radius, sonst wird der Rand angeschnitten).
 */
export interface Pt { x: number; y: number }
export type TextureKind = "lines" | "cross" | "diamond" | "waves" | "zigzag" | "brick" | "hex" | "scales" | "basket" | "rays" | "rings" | "dots" | "hammer";
export const TEXTURE_KINDS: TextureKind[] = ["lines", "cross", "diamond", "waves", "zigzag", "brick", "hex", "scales", "basket", "rays", "rings", "dots", "hammer"];
export interface TextureOpts { kind: TextureKind; spacing: number; angle: number; inset: number; seed: number }
export interface Texture { lines: { pts: Pt[]; closed: boolean }[]; dots: Pt[]; tooMany: boolean }
